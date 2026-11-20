#!/usr/bin/env python3
"""Check the native VT anonymous initial screen and publish fixed receipts."""

import json
import os
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program.process import execute
from hostserver_verification import Parser, native_binary

RECEIPT_LIMIT = 512
PREDICATES = ("ok", "fixed_labels", "vt220", "echo", "sga", "local_close")


def receipt(stdout):
    if len(stdout) > RECEIPT_LIMIT or stdout.count(b"\n") != 1 or not stdout.endswith(b"\n"):
        raise ValueError("receipt")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("receipt")
            result[key] = value
        return result

    observed = json.loads(stdout, object_pairs_hook=unique)
    expected = {*PREDICATES, "scenario", "rows", "columns", "binary", "application_input"}
    if type(observed) is not dict or set(observed) != expected:
        raise ValueError("receipt")
    if any(observed[key] is not True for key in PREDICATES):
        raise ValueError("receipt")
    if observed["binary"] is not False or observed["application_input"] is not False:
        raise ValueError("receipt")
    if (
        observed["scenario"] != "initial_screen"
        or type(observed["rows"]) is not int
        or type(observed["columns"]) is not int
        or (observed["rows"], observed["columns"]) != (24, 80)
    ):
        raise ValueError("receipt")
    return observed


def run(args):
    if not 1 <= args.port <= 65535 or not 1 <= args.repeat <= 8 or not 100 <= args.timeout_ms <= 60_000:
        raise ValueError("configuration")
    if re.fullmatch(r"[A-Z][A-Z0-9_]{0,63}", args.env_prefix) is None:
        raise ValueError("configuration")
    host = os.environ.get(f"{args.env_prefix}_HOST", "")
    if not 1 <= len(host.encode("utf-8")) <= 253:
        raise ValueError("configuration")
    binary = native_binary(Path(args.binary))
    request = json.dumps({"host": host, "port": args.port, "timeout_ms": args.timeout_ms}).encode("ascii")
    for attempt in range(1, args.repeat + 1):
        result = execute(
            [str(binary), "--initial-screen"], request, args.timeout_ms + 3_000,
            output_limit=RECEIPT_LIMIT, stderr_limit=RECEIPT_LIMIT,
        )
        if result["reason"] or result["exit_code"] != 0 or not result["child_stopped"] or result["stderr"]:
            raise ValueError("probe")
        observed = receipt(result["stdout"])
        print(json.dumps({"attempt": attempt, **observed}, separators=(",", ":")), flush=True)


def main():
    parser = Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--env-prefix", default="VERIFY")
    parser.add_argument("--port", type=int, default=23)
    parser.add_argument("--timeout-ms", type=int, default=12_000)
    parser.add_argument("--repeat", type=int, default=2)
    try:
        run(parser.parse_args())
    except (OSError, ValueError, KeyboardInterrupt):
        print('{"ok":false,"stage":"verification"}', flush=True)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
