#!/usr/bin/env python3
"""Closed own-home IFS lifecycle verification runner (T11.ifs-live-*)."""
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
    "file_open",
    "home_stat",
    "mkdir",
    "write_file",
    "list_dir",
    "read_file",
    "update_file",
    "rename_file",
    "read_renamed",
    "delete_file",
    "rmdir",
    "file_closed",
)

STEP_FAILURES = {
    "file_open": frozenset(("unavailable",)),
    "home_stat": frozenset(("home_unavailable",)),
    "mkdir": frozenset(("mkdir_refused", "mkdir_not_sent", "mkdir_unknown")),
    "write_file": frozenset(("write_failed",)),
    "list_dir": frozenset(("list_failed", "list_missing")),
    "read_file": frozenset(("read_mismatch",)),
    "update_file": frozenset(("update_failed",)),
    "rename_file": frozenset(("rename_refused", "rename_not_sent", "rename_unknown")),
    "read_renamed": frozenset(("renamed_mismatch",)),
    "delete_file": frozenset(("delete_refused", "delete_not_sent", "delete_unknown")),
    "rmdir": frozenset(("rmdir_refused", "rmdir_not_sent", "rmdir_unknown", "rmdir_unconfirmed")),
    "file_closed": frozenset(("local_close",)),
}


def parser():
    p = Parser(prog="hostserver-ifs-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=15_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--file-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    options.scenario = "ifs_lifecycle"
    return build_request(
        options,
        environment,
        (("signon", options.signon_port), ("file", options.file_port)),
    )


def decode(raw, scenario):
    common.require(scenario == "ifs_lifecycle")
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
        options, environment, executor, request, decode, "native_ifs_lifecycle_verification"
    )


def main(argv=None):
    return publish_main(parser, run, "hostserver-ifs-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
