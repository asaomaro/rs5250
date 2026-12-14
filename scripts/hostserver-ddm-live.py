#!/usr/bin/env python3
"""Closed own-library DDM member open/write/close lifecycle verification runner (T11.ddm-live-*)."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program import contract as common
from hostserver_program.process import execute
from hostserver_verification import (
    Parser,
    build_request,
    publish_main,
    run_repetitions,
)

STEPS = (
    "command_open",
    "own_library",
    "pf_created",
    "ddm_authenticated",
    "member_opened",
    "write_one",
    "write_many",
    "member_closed",
    "ddm_closed",
    "pf_deleted",
    "pf_absent",
    "command_closed",
)

STEP_FAILURES = {
    "command_open": frozenset(("unavailable",)),
    "own_library": frozenset(("own_library_missing", "own_library_invalid")),
    "pf_created": frozenset(("pf_create_failed", "pf_create_refused")),
    "ddm_authenticated": frozenset(("ddm_unavailable",)),
    "member_opened": frozenset(("member_open_failed", "member_metadata_mismatch")),
    "write_one": frozenset(("write_one_failed",)),
    "write_many": frozenset(("write_many_failed",)),
    "member_closed": frozenset(("member_close_failed",)),
    "ddm_closed": frozenset(("ddm_close_failed",)),
    "pf_deleted": frozenset(("pf_delete_failed", "pf_delete_refused")),
    "pf_absent": frozenset(("pf_absence_unconfirmed", "pf_still_present")),
    "command_closed": frozenset(("command_close_failed",)),
}


def parser():
    p = Parser(prog="hostserver-ddm-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=15_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--ccsid", type=int, default=37)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--command-port", type=int)
    p.add_argument("--ddm-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    options.scenario = "ddm_lifecycle"
    if not 1 <= options.ccsid < 65535:
        raise ValueError()

    def extra(_field):
        return {"ddm_ccsid": options.ccsid}, []

    return build_request(
        options,
        environment,
        (
            ("signon", options.signon_port),
            ("command", options.command_port),
            ("ddm", options.ddm_port),
        ),
        extra=extra,
    )


def decode(raw, scenario):
    common.require(scenario == "ddm_lifecycle")
    try:
        value = common.decode_document(raw)
        common.keys(value, ("version", "scenario", "ok", "steps", "failure"))
        common.require(
            type(value["version"]) is int
            and value["version"] == 1
            and value["scenario"] == scenario
        )
        common.boolean(value["ok"])
        steps = value["steps"]
        common.require(type(steps) is list and len(steps) <= len(STEPS))
        common.require(tuple(steps) == STEPS[: len(steps)])
        if value["ok"]:
            common.require(len(steps) == len(STEPS) and value["failure"] is None)
        else:
            common.require(len(steps) < len(STEPS))
            fail = value["failure"]
            common.keys(fail, ("step", "kind"))
            common.require(fail["step"] == STEPS[len(steps)])
            common.choice(fail["kind"], STEP_FAILURES[fail["step"]])
        return value
    except (ValueError, TypeError, KeyError, RecursionError):
        raise common.InvalidReceipt("invalid_receipt") from None


def run(options, environment, executor=execute):
    return run_repetitions(
        options, environment, executor, request, decode, "native_ddm_lifecycle_verification"
    )


def main(argv=None):
    return publish_main(parser, run, "hostserver-ddm-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
