#!/usr/bin/env python3
"""指定した同OSのネイティブSQL検証を実行し、確認済みの結果だけを返す。"""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hostserver_database_contract as contract
from hostserver_program.process import execute
from hostserver_verification import (
    Parser, build_request, publish_main, run_repetitions,
)


def parser():
    p = Parser(prog="hostserver-database-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--scenario", required=True, choices=contract.SCENARIOS)
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=25_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--database-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def request(options, environment):
    return build_request(
        options, environment,
        (("signon", options.signon_port), ("database", options.database_port)),
        control_factor=options.scenario == "cancel", minimum_runs=1,
    )


def run(options, environment, executor=execute):
    return run_repetitions(options, environment, executor, request, contract.decode, "native_database_verification")


def main(argv=None):
    return publish_main(parser, run, "hostserver-database-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
