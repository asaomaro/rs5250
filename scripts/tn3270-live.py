#!/usr/bin/env python3
"""Run the native anonymous initial-screen probe and publish only fixed receipts."""

import json
import os
from pathlib import Path
import re
import sys

# Load only the checkout's process owner and admission helpers in isolated mode.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program.process import execute
from hostserver_verification import Parser, native_binary

RECEIPT_LIMIT = 512


def unique_receipt(stdout):
    if len(stdout) > RECEIPT_LIMIT or stdout.count(b"\n") != 1 or not stdout.endswith(b"\n"):
        raise ValueError("receipt")

    def unique(pairs):
        result = {}
        for name, value in pairs:
            if name in result:
                raise ValueError("receipt")
            result[name] = value
        return result

    return json.loads(stdout, object_pairs_hook=unique)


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
        observed = unique_receipt(result["stdout"])
        if type(observed) is not dict or set(observed) != {
            "ok", "scenario", "rows", "columns", "physical_attributes",
            "fixed_labels", "masked_input", "visible_input", "local_close",
        }:
            raise ValueError("receipt")
        if any(observed[key] is not True for key in (
            "ok", "fixed_labels", "masked_input", "visible_input", "local_close",
        )):
            raise ValueError("receipt")
        if (observed["scenario"] != "initial_screen"
            or any(type(observed[key]) is not int for key in ("rows", "columns"))
            or (observed["rows"], observed["columns"]) != (24, 80)):
            raise ValueError("receipt")
        fields = observed["physical_attributes"]
        if type(fields) is not int or not 2 <= fields <= 1920:
            raise ValueError("receipt")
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
