#!/usr/bin/env python3
"""Node不要のnative program検証。秘密は明示envからstdinへ、記録は閉じたmetadataだけ。"""
import argparse
import json
import os
from pathlib import Path
import re
import signal
import sys

# Only trusted modules beside this checkout-owned script are loaded in isolated Python mode.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program import contract
from hostserver_program.process import execute

INPUT_LIMIT = 1_048_576
MAX_RUNS = 8
REPORT_LIMIT = MAX_RUNS * contract.OUTPUT_LIMIT + 8192


class ConfigurationError(ValueError):
    """Payload-free admission error; argparse and OS errors must not echo an argv or env value."""


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise ConfigurationError("invalid_arguments")


def parser():
    """CLI has one trusted native binary, two fixed scenarios and an explicit credential provider."""
    p = Parser(prog="hostserver-program-live.py", description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--scenario", required=True, choices=("read_only", "queue"))
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=10_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--command-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def _units(value):
    """UTF16 units are the new probe's explicit stdin format; no old value/config conversion."""
    raw = value.encode("utf-16-le", errors="strict")
    return [int.from_bytes(raw[i:i + 2], "little") for i in range(0, len(raw), 2)]


def _native_binary(path):
    """A native controller must own the native process, not a WSL interoperability relay."""
    path = path.resolve(strict=True)
    with path.open("rb") as file:
        magic = file.read(4)
    if os.name == "nt":
        good = magic[:2] == b"MZ"
    elif sys.platform.startswith("linux"):
        good = magic == b"\x7fELF"
    else:
        good = False
    if not good:
        raise ConfigurationError("invalid_configuration")
    return path


def request(options, environment):
    """Admit all bounded explicit inputs before launch; no env-file or profile discovery occurs."""
    try:
        if not re.fullmatch(r"[A-Z][A-Z0-9_]{0,31}", options.env_prefix):
            raise ValueError()
        if not 2 <= options.repeat <= MAX_RUNS or not 1 <= options.deadline_ms <= 300_000:
            raise ValueError()
        if not all(1 <= n <= 30_000 for n in (options.operation_timeout_ms, options.bootstrap_timeout_ms)):
            raise ValueError()
        ports = {}
        for key, value in (("signon", options.signon_port), ("command", options.command_port)):
            if value is not None:
                if not 1 <= value <= 65535:
                    raise ValueError()
                ports[key] = value
        def field(name):
            value = environment[options.env_prefix + "_" + name]
            if type(value) is not str:
                raise ValueError()
            return value
        host, user, password = (field(name) for name in ("HOST", "USER", "PASSWORD"))
        host_bytes = host.encode("utf-8", errors="strict")
        user_units, password_units = _units(user), _units(password)
        if not 1 <= len(host_bytes) <= 253 or not 1 <= len(user_units) <= 10 or len(password_units) > 128:
            raise ValueError()
        if len(options.ca_der) > 16 or (options.security == "plaintext" and options.ca_der):
            raise ValueError()
        ca, total = [], 0
        for path in options.ca_der:
            with path.open("rb") as file:
                data = file.read(65_537)
            total += len(data)
            if not 1 <= len(data) <= 65_536 or total > 131_072:
                raise ValueError()
            ca.append(list(data))
        if options.security == "tls" and not ca:
            raise ValueError()
        value = {"version": 1, "scenario": options.scenario,
                 "config": {"host": list(host_bytes), "security": options.security,
                            "ca": ca, "ports": ports, "timeout_ms": options.bootstrap_timeout_ms},
                 "user": user_units, "password": password_units,
                 "operation_timeout_ms": options.operation_timeout_ms}
        sensitive = [host, user, password]
        factor = environment.get(options.env_prefix + "_FACTOR")
        if factor is not None:
            if type(factor) is not str or not 1 <= len(factor.encode("utf-8", errors="strict")) <= 4096:
                raise ValueError()
            value["factor"] = _units(factor)
            sensitive.append(factor)
        payload = bytearray()
        for text in json.JSONEncoder(ensure_ascii=True, separators=(",", ":")).iterencode(value):
            part = text.encode("ascii")
            if len(payload) + len(part) > INPUT_LIMIT:
                raise ValueError()
            payload.extend(part)
        binary = _native_binary(options.binary)
        return binary, payload, sensitive
    except (OSError, ValueError, KeyError, TypeError, OverflowError):
        raise ConfigurationError("invalid_configuration") from None


def needles(values):
    """Check bounded raw/JSON/UTF16 forms as defense in addition to the closed metadata schema.

    Short values cannot be usefully distinguished from ordinary metadata bytes;
    schema validation remains mandatory. CPython/allocator/OS copy erasure is not guaranteed.
    """
    out = set()
    for original in values:
        for text in (original, original.upper()):
            if len(text) < 4:
                continue
            for encoding in ("utf-8", "utf-16-le", "utf-16-be"):
                out.add(text.encode(encoding))
            out.add(json.dumps(text, ensure_ascii=True, separators=(",", ":")).encode("ascii"))
            units = _units(text)
            for separators in ((",", ":"), (", ", ": ")):
                out.add(json.dumps(units, separators=separators).encode("ascii"))
    return out


def checked_run(raw, scenario, forbidden):
    """Only a complete bounded receipt with matching process exit may be copied to an artifact."""
    base = {"ok": False, "status": raw["reason"], "exit_code": raw["exit_code"],
            "child_stopped": raw["child_stopped"], "outcome": "unknown", "receipt": None}
    if raw["reason"] is not None:
        return base
    if not raw["child_stopped"]:
        base["status"] = "teardown_failed"
        return base
    leaked = any(value in raw["stdout"] or value in raw["stderr"] for value in forbidden)
    if raw["stderr"]:
        base["status"] = "secret_output" if leaked else "unexpected_stderr"
        return base
    if raw["exit_code"] == 2 and raw["stdout"] == b'{"version":1,"error":"invalid_request"}':
        base.update(status="probe_rejected", outcome="not_started")
        return base
    if raw["exit_code"] not in (0, 1):
        base["status"] = "secret_output" if leaked else "process_exit"
        return base
    try:
        receipt = contract.decode(raw["stdout"], scenario)
    except contract.InvalidReceipt:
        base["status"] = "secret_output" if leaked else "invalid_receipt"
        return base
    if raw["exit_code"] != int(not receipt["ok"]):
        base["status"] = "exit_mismatch"
        return base
    # Validated strings are fixed public tokens. A password that coincides with
    # "ready" or a numeric elapsed value must not turn known metadata into a leak.
    base.update(ok=receipt["ok"], status="verified" if receipt["ok"] else "probe_failed",
                outcome="reported", receipt=receipt)
    return base


def run(options, environment, executor=execute):
    """Each requested successful repetition is a fresh process; any failure stops subsequent runs."""
    binary, payload, sensitive = request(options, environment)
    forbidden = needles(sensitive)
    runs = []
    try:
        for _ in range(options.repeat):
            raw = executor([str(binary)], payload, options.deadline_ms)
            result = checked_run(raw, options.scenario, forbidden)
            runs.append(result)
            # A failure is never a trigger for an automatic retry or a new cleanup connection.
            if not result["ok"]:
                break
        return {"version": 1, "kind": "native_program_verification", "scenario": options.scenario,
                "platform": "windows" if os.name == "nt" else "linux",
                "requested_runs": options.repeat, "completed_runs": len(runs),
                "ok": len(runs) == options.repeat and all(row["ok"] for row in runs), "runs": runs}
    finally:
        # Only the initialized mutable stdin copy can be overwritten; immutable Python copies remain outside the guarantee.
        payload[:] = b"\0" * len(payload)


def _interrupt(signum, frame):
    raise KeyboardInterrupt()


def main(argv=None):
    """Publish one safe JSON document; no raw parser, OS, argument or credential exception is logged."""
    previous = {}
    try:
        options = parser().parse_args(argv)
        for name in ("SIGTERM", "SIGHUP"):
            if hasattr(signal, name):
                number = getattr(signal, name)
                previous[number] = signal.signal(number, _interrupt)
        report = run(options, os.environ)
        code = 0 if report["ok"] else 1
    except ConfigurationError as error:
        report, code = {"version": 1, "error": error.args[0]}, 2
    except KeyboardInterrupt:
        report, code = {"version": 1, "error": "interrupted", "outcome": "unknown"}, 1
    except Exception:
        report, code = {"version": 1, "error": "harness_failure", "outcome": "unknown"}, 1
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)
    encoded = (json.dumps(report, ensure_ascii=True, separators=(",", ":")) + "\n").encode("ascii")
    if len(encoded) > REPORT_LIMIT:
        encoded, code = b'{"version":1,"error":"report_limit","outcome":"unknown"}\n', 1
    try:
        view = memoryview(encoded)
        while view:
            count = os.write(sys.stdout.fileno(), view)
            if not count:
                raise OSError()
            view = view[count:]
    except OSError:
        try:
            os.write(sys.stderr.fileno(), b"hostserver-program-live: publication_failed\n")
        except OSError:
            pass
        return 3
    return code


if __name__ == "__main__":
    raise SystemExit(main())
