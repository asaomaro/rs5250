#!/usr/bin/env python3
"""Closed own-job Spool lifecycle verification runner (T11.spool-live-*)."""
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
    "spool_created",
    "spool_listed",
    "command_closed",
    "print_open",
    "scs_attributes",
    "waiting_message_checked",
    "eof",
    "spool_closed",
    "scs_decoded",
    "spool_deleted",
    "spool_absent",
    "print_closed",
)

STEP_FAILURES = {
    "command_open": frozenset(("unavailable",)),
    "spool_created": frozenset(("spool_create_failed", "spool_create_refused")),
    "spool_listed": frozenset(("spool_list_failed", "spool_not_found")),
    "command_closed": frozenset(("command_close_failed",)),
    "print_open": frozenset(("print_unavailable",)),
    "scs_attributes": frozenset(("attributes_failed", "scs_unavailable")),
    "waiting_message_checked": frozenset(("unexpected_waiting_message", "waiting_message_failed")),
    "eof": frozenset(("read_failed",)),
    "spool_closed": frozenset(("spool_close_failed",)),
    "scs_decoded": frozenset(("scs_decode_failed",)),
    "spool_deleted": frozenset(("delete_refused", "delete_not_sent", "delete_unknown")),
    "spool_absent": frozenset(("absence_unconfirmed",)),
    "print_closed": frozenset(("print_close_failed",)),
}


def parser():
    p = Parser(prog="hostserver-spool-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=15_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--command-port", type=int)
    p.add_argument("--print-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    options.scenario = "spool_lifecycle"
    return build_request(
        options,
        environment,
        (
            ("signon", options.signon_port),
            ("command", options.command_port),
            ("print", options.print_port),
        ),
    )


def decode(raw, scenario):
    common.require(scenario == "spool_lifecycle")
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
        options, environment, executor, request, decode, "native_spool_lifecycle_verification"
    )


def main(argv=None):
    return publish_main(parser, run, "hostserver-spool-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
