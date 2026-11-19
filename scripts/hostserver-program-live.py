#!/usr/bin/env python3
"""Node不要のnative program検証。秘密は明示envからstdinへ、記録は閉じたmetadataだけ。"""
from pathlib import Path
import sys

# Only trusted modules beside this checkout-owned script are loaded in isolated Python mode.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program import contract
from hostserver_program.process import execute
from hostserver_verification import (
    ConfigurationError, INPUT_LIMIT, Parser, _units, build_request, needles, publish_main,
    run_repetitions, checked_run as validate_process_receipt,
)


def parser():
    """CLI has one trusted native binary, fixed scenarios and an explicit credential provider."""
    p = Parser(prog="hostserver-program-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--scenario", required=True, choices=("read_only", "queue", "lists", "spool"))
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=10_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--command-port", type=int)
    p.add_argument("--print-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    return build_request(
        options, environment,
        (("signon", options.signon_port), ("command", options.command_port), ("print", options.print_port)),
    )


def checked_run(raw, scenario, forbidden):
    return validate_process_receipt(raw, scenario, forbidden, contract.decode)


def run(options, environment, executor=execute):
    return run_repetitions(options, environment, executor, request, contract.decode, "native_program_verification")


def main(argv=None):
    return publish_main(parser, run, "hostserver-program-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
