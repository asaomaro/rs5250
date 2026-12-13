#!/usr/bin/env python3
"""Closed job-local QTEMP Data Queue lifecycle verification runner (T11.dtaq-live-*)."""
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
    "data_queue_open",
    "created",
    "attributes",
    "sent",
    "peeked",
    "received",
    "waited_empty",
    "deleted",
    "absent_after_delete",
    "closed",
)

STEP_FAILURES = {
    "data_queue_open": frozenset(("unavailable",)),
    "created": frozenset(("create_refused", "create_not_sent", "create_unknown")),
    "attributes": frozenset(("attributes_failed", "attributes_mismatch")),
    "sent": frozenset(("send_refused", "send_not_sent", "send_unknown")),
    "peeked": frozenset(("peek_failed", "peek_mismatch")),
    "received": frozenset(("receive_failed", "receive_mismatch")),
    "waited_empty": frozenset(("wait_failed", "wait_not_empty")),
    "deleted": frozenset(("delete_refused", "delete_not_sent", "delete_unknown")),
    "absent_after_delete": frozenset(("absence_unconfirmed",)),
    "closed": frozenset(("local_close",)),
}


def parser():
    p = Parser(prog="hostserver-dtaq-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=15_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--ccsid", type=int, default=37)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--data-queue-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    options.scenario = "data_queue_lifecycle"
    if not 1 <= options.ccsid < 65535:
        raise ValueError()

    def extra(_field):
        return {"data_queue_ccsid": options.ccsid}, []

    return build_request(
        options,
        environment,
        (("signon", options.signon_port), ("data_queue", options.data_queue_port)),
        extra=extra,
    )


def decode(raw, scenario):
    common.require(scenario == "data_queue_lifecycle")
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
        options, environment, executor, request, decode, "native_dtaq_lifecycle_verification"
    )


def main(argv=None):
    return publish_main(parser, run, "hostserver-dtaq-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
