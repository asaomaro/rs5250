#!/usr/bin/env python3
"""Run a native TN5250 display probe with explicit input and a fixed receipt."""

import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hostserver_program import contract
from hostserver_program.process import execute
from hostserver_verification import (
    ConfigurationError, Parser, native_binary, publish_main, run_repetitions,
)

SCENARIOS = ("anonymous", "manual_signon", "seeded_signon")
FIELDS = (
    "connected", "signon_form", "credentials_submitted", "authenticated_menu",
    "signoff_submitted", "signoff_confirmed", "local_stopped", "proof_prepared",
)
ERRORS = {
    "transport", "unsupported_display", "invalid_order", "invalid_address", "display_limit",
    "display", "timeout", "authentication_provider", "invalid_startup", "device_in_use",
    "startup_rejected", "peer_terminated", "wire", "closed", "screen_limit", "no_input_version",
    "admission", "input_refused", "field_shape", "field_position", "unexpected_auto_enter",
    "aid_not_confirmed_locally", "signon_rejected", "command_field", "probe_timeout",
}


def parser():
    command = Parser(prog="tn5250-session-live.py", description=__doc__)
    command.add_argument("--binary", required=True, type=Path)
    command.add_argument("--scenario", required=True, choices=SCENARIOS)
    command.add_argument("--env-prefix", default="VERIFY")
    command.add_argument("--port", type=int, default=23)
    command.add_argument("--repeat", type=int, default=2)
    command.add_argument("--deadline-ms", type=int, default=105_000)
    command.add_argument("--password-level", type=int, choices=range(5))
    return command


def request(options, environment):
    if (
        not re.fullmatch(r"[A-Z][A-Z0-9_]{0,31}", options.env_prefix)
        or not 1 <= options.port <= 65535
        or options.repeat not in (1, 2)
        or not 1000 <= options.deadline_ms <= 120_000
        or (options.scenario == "seeded_signon") != (options.password_level is not None)
    ):
        raise ConfigurationError("invalid_arguments")
    binary = native_binary(options.binary)
    prefix = options.env_prefix
    host = environment.get(prefix + "_HOST", "")
    if not 1 <= len(host) <= 253 or not host.isascii() or host.strip() != host:
        raise ConfigurationError("invalid_configuration")
    document = {"version": 1, "host": host, "port": options.port, "plaintext": True,
                "scenario": options.scenario}
    sensitive = [host]
    if options.scenario != "anonymous":
        user = environment.get(prefix + "_USER", "")
        password = environment.get(prefix + "_PASSWORD", "")
        if not re.fullmatch(r"[A-Za-z0-9_@$#]{1,10}", user) or not re.fullmatch(r"[ -~]{1,128}", password):
            raise ConfigurationError("invalid_configuration")
        document.update(user=user, password=password)
        sensitive.extend((user, password))
    if options.scenario == "seeded_signon":
        document["password_level"] = options.password_level
    payload = bytearray(json.dumps(document, ensure_ascii=True, separators=(",", ":")), "ascii")
    return binary, payload, sensitive


def decode(raw, scenario):
    result = contract.decode_document(raw)
    contract.keys(result, ("version", "scenario", "ok", "error", "evidence"))
    contract.integer(result["version"], 1, 1)
    contract.require(result["scenario"] == scenario)
    contract.boolean(result["ok"])
    if result["ok"]:
        contract.require(result["error"] is None)
    else:
        contract.choice(result["error"], ERRORS)
    evidence = result["evidence"]
    contract.keys(evidence, FIELDS)
    for name in FIELDS:
        contract.boolean(evidence[name])
    chain = [evidence[name] for name in (
        "connected", "authenticated_menu", "signoff_submitted", "signoff_confirmed",
    )]
    contract.require(chain == sorted(chain, reverse=True))
    contract.require(not evidence["local_stopped"] or evidence["connected"])
    contract.require(not (evidence["signon_form"] or evidence["proof_prepared"]) or evidence["connected"])
    if scenario == "anonymous":
        contract.require(
            not any(chain[1:]) and not evidence["credentials_submitted"] and not evidence["proof_prepared"]
        )
        contract.require(not result["ok"] or evidence["signon_form"])
    elif scenario == "manual_signon":
        contract.require(not evidence["proof_prepared"])
        contract.require(not evidence["credentials_submitted"] or evidence["signon_form"])
        contract.require(not evidence["authenticated_menu"] or evidence["credentials_submitted"])
    else:
        contract.require(not evidence["credentials_submitted"])
        contract.require(not evidence["authenticated_menu"] or evidence["proof_prepared"])
    if scenario != "anonymous" and result["ok"]:
        contract.require(all(chain))
    contract.require(not result["ok"] or evidence["local_stopped"])
    return result


def run(options, environment, executor=execute):
    return run_repetitions(options, environment, executor, request, decode, "native_display_verification")


def main(argv=None):
    return publish_main(parser, run, "tn5250-session-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
