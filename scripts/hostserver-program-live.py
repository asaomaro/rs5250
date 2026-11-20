#!/usr/bin/env python3
"""Node不要のnative program検証。秘密は明示envからstdinへ、記録は閉じたmetadataだけ。"""
from pathlib import Path
import re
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
    p.add_argument("--scenario", required=True, choices=("read_only", "queue", "lists", "spool", "ifs", "data_queue", "ddm"))
    p.add_argument("--security", required=True, choices=("plaintext", "tls"))
    p.add_argument("--env-prefix", default="VERIFY")
    p.add_argument("--repeat", type=int, default=2)
    p.add_argument("--deadline-ms", type=int, default=60_000)
    p.add_argument("--operation-timeout-ms", type=int, default=10_000)
    p.add_argument("--bootstrap-timeout-ms", type=int, default=10_000)
    p.add_argument("--signon-port", type=int)
    p.add_argument("--command-port", type=int)
    p.add_argument("--print-port", type=int)
    p.add_argument("--file-port", type=int)
    p.add_argument("--data-queue-port", type=int)
    p.add_argument("--ddm-port", type=int)
    p.add_argument("--ca-der", type=Path, action="append", default=[])
    return p


def ifs_fields(field):
    """Admit one project-owned fixture beneath the authenticated profile's home."""
    fixture = field("IFS_FIXTURE")
    ccsid = field("IFS_CCSID")
    names = fixture.split("/")
    if len(names) != 2 or any(
        name in (".", "..") or re.fullmatch(r"[A-Za-z0-9_.-]{1,64}", name) is None
        for name in names
    ):
        raise ValueError()
    if re.fullmatch(r"[0-9]{1,5}", ccsid) is None or not 1 <= int(ccsid) < 65535:
        raise ValueError()
    return {"ifs_fixture": list(fixture.encode("ascii")), "ifs_ccsid": int(ccsid)}, [fixture, *names]


def data_queue_fields(field):
    """Name only a queue in the job-local library, using an explicit system CCSID."""
    name = field("DATA_QUEUE_NAME")
    ccsid = field("DATA_QUEUE_CCSID")
    if re.fullmatch(r"[A-Z$#@][A-Z0-9_$#@]{0,9}", name) is None:
        raise ValueError()
    if re.fullmatch(r"[0-9]{1,5}", ccsid) is None or not 1 <= int(ccsid) < 65535:
        raise ValueError()
    return {"data_queue_name": list(name.encode("ascii")), "data_queue_ccsid": int(ccsid)}, [name]


def ddm_fields(field):
    """The DDM verification request carries only the system CCSID."""
    ccsid = field("DDM_CCSID")
    if re.fullmatch(r"[0-9]{1,5}", ccsid) is None or not 1 <= int(ccsid) < 65535:
        raise ValueError()
    return {"ddm_ccsid": int(ccsid)}, []


def request(options, environment):
    if options.ddm_port is not None and options.scenario != "ddm":
        raise ConfigurationError("invalid_configuration")
    ports = (
        ("signon", options.signon_port), ("command", options.command_port),
        ("print", options.print_port), ("file", options.file_port),
        ("data_queue", options.data_queue_port), ("ddm", options.ddm_port),
    )
    extra = {"ifs": ifs_fields, "data_queue": data_queue_fields, "ddm": ddm_fields}.get(options.scenario)
    return build_request(options, environment, ports, extra=extra)


def checked_run(raw, scenario, forbidden):
    return validate_process_receipt(raw, scenario, forbidden, contract.decode)


def run(options, environment, executor=execute):
    return run_repetitions(options, environment, executor, request, contract.decode, "native_program_verification")


def main(argv=None):
    return publish_main(parser, run, "hostserver-program-live", argv)


if __name__ == "__main__":
    raise SystemExit(main())
