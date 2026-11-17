"""Independent synthetic metadata and child processes; no Node/ACS/host/network fixture."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time

READ_LABELS = "job_before existence job_after pcml_job service_first service_second pcml_first pcml_second definition defined_command job_final".split()
CYCLE_LABELS = "send same same_again old any_empty first_same remove empty_after_remove".split()


def client_error(phase="program", error="timeout", delivery="possibly_sent"):
    return {"error": error, "phase": phase, "delivery": delivery, "closed": True, "host_return_code": None}


def row(label, queue=False, cycle=None):
    value = {"step": label, "ok": True, "wire_return_code": 0, "typed": "ok",
             "disposition": "ready", "delivery": "reply_received", "api_provided": None,
             "api_available": None, "errno": None, "cached": label == "defined_command", "failure": None}
    if queue:
        value.update(cycle=cycle, empty=None, partial=None, key_usable=None, elapsed_ms=None)
        if label.startswith("absence_"):
            value.update(wire_return_code=1024, typed="absent_confirmed")
        if label in ("same", "same_again", "old", "first_same", "remove"):
            value.update(empty=False, partial=False, key_usable=label != "remove")
        if label in ("any_empty", "empty_after_remove", "wait_empty"):
            value["empty"] = True
        if label == "wait_empty":
            value["elapsed_ms"] = 1000
    elif label == "defined_command":
        value.update(wire_return_code=1024, typed="expected_host_refusal")
    elif label in ("service_first", "service_second", "pcml_first", "pcml_second"):
        value.update(errno=-(1 << 31), api_provided=0, api_available=0)
    return value


def readonly():
    return {"version": 1, "scenario": "read_only", "ok": True,
            "steps": [row(label) for label in READ_LABELS],
            "comparisons": {"job_equal": True, "getters_equal": True},
            "close": {"attempted": True, "ok": True, "failure": None}, "failure": None}


def queue():
    steps = [row(label, True) for label in ("job_before", "absence_before_create", "create", "post_create_job")]
    steps += [row(label, True, cycle) for cycle in range(3) for label in CYCLE_LABELS]
    steps += [row(label, True) for label in ("wait_empty", "pre_cleanup_job", "delete", "absence_after_delete")]
    return {"version": 1, "scenario": "queue", "ok": True, "steps": steps,
            "ownership": {"creation": "confirmed", "job": "matched", "remote_unknown": False},
            "cleanup": {"attempted": True, "job_checked": True, "ok": True, "deleted": True,
                        "absence_confirmed": True, "reason": "completed"},
            "close": {"attempted": True, "ok": True, "failure": None}, "failure": None}


def initial_queue():
    value = queue()
    value.update(ok=False, steps=[], failure=client_error("attributes"))
    value["ownership"] = {"creation": "not_created", "job": "unconfirmed", "remote_unknown": False}
    value["cleanup"] = {"attempted": False, "job_checked": False, "ok": False, "deleted": False,
                        "absence_confirmed": False, "reason": "not_created"}
    value["close"] = {"attempted": False, "ok": False, "failure": None}
    return value


def failed_queue(kind):
    value = queue()
    value["ok"] = False
    if kind == "main":
        value["steps"] = value["steps"][:5] + value["steps"][-3:]
        value["steps"][4].update(ok=False, typed="api_refusal", api_provided=0, api_available=24)
    elif kind == "close":
        value["close"] = {"attempted": True, "ok": False, "failure": client_error("close")}
    elif kind == "absence":
        value["steps"][-1].update(ok=False, typed="absence_unconfirmed")
        value["ownership"]["remote_unknown"] = True
        value["cleanup"].update(ok=False, absence_confirmed=False, reason="absence_unconfirmed")
    elif kind == "delete":
        value["steps"] = value["steps"][:-1]
        value["steps"][-1].update(ok=False, typed="host_refusal", wire_return_code=1024)
        value["ownership"]["remote_unknown"] = True
        value["cleanup"].update(ok=False, deleted=False, absence_confirmed=False, reason="delete_unconfirmed")
    elif kind == "cleanup_job":
        value["steps"] = value["steps"][:-2]
        value["steps"][-1].update(ok=False, typed="api_refusal", api_provided=0, api_available=24)
        value["ownership"].update(job="unconfirmed", remote_unknown=True)
        value["cleanup"].update(attempted=False, ok=False, deleted=False, absence_confirmed=False,
                                reason="pre_cleanup_job_unconfirmed")
    elif kind in ("preexisting", "uncertain", "post_job", "admission", "fatal"):
        original = value
        value = initial_queue()
        value.update(failure=None, close={"attempted": True, "ok": True, "failure": None})
        if kind == "preexisting":
            value["steps"] = original["steps"][:2]
            value["steps"][-1].update(ok=False, typed="preexisting", wire_return_code=0)
            value["cleanup"]["reason"] = "preexisting"
        elif kind == "uncertain":
            value["steps"] = original["steps"][:3]
            value["steps"][-1].update(ok=False, typed="conversation_failed", wire_return_code=None,
                                      disposition="closed", delivery="possibly_sent", failure=client_error("command"))
            value["ownership"].update(creation="unconfirmed", remote_unknown=True)
            value["cleanup"]["reason"] = "create_unconfirmed"
            value["close"] = {"attempted": False, "ok": False, "failure": None}
        elif kind == "post_job":
            value["steps"] = original["steps"][:4]
            value["steps"][-1].update(ok=False, typed="comparison_mismatch")
            value["ownership"].update(creation="confirmed", job="mismatch", remote_unknown=True)
            value["cleanup"]["reason"] = "post_create_job_unconfirmed"
        elif kind == "admission":
            value["steps"] = [row("admission", True)]
            value["steps"][0].update(ok=False, typed="input_rejected", wire_return_code=None,
                                     delivery="not_sent")
        else:
            value["steps"] = original["steps"][:6]
            value["steps"][-1].update(ok=False, typed="host_refusal", wire_return_code=257,
                                      disposition="closed", empty=None, partial=None, key_usable=None)
            value["ownership"].update(creation="confirmed", job="matched", remote_unknown=True)
            value["cleanup"]["reason"] = "conversation_closed"
            value["close"] = {"attempted": False, "ok": False, "failure": None}
    return value


def child(mode, extra):
    """A synthetic executable obeys stdin EOF before effect, just like the trusted native probe."""
    if mode == "ignore_stdin":
        time.sleep(60)
        return
    data = sys.stdin.buffer.read()
    request = json.loads(data)
    value = queue() if request["scenario"] == "queue" else readonly()
    code = 0
    if mode.startswith("descendant_"):
        child = subprocess.Popen([sys.executable, "-I", "-c", "import time;time.sleep(60)"])
        Path(extra[0]).write_text(str(child.pid), encoding="ascii")
        if mode == "descendant_timeout":
            time.sleep(60)
    if mode == "environment":
        if any(key in os.environ for key in ("VERIFY_PASSWORD", "HTTP_PROXY", "NODE_OPTIONS")):
            os.write(2, b"inherited_environment")
            return 99
        if Path(os.environ["PATH"]).exists():
            return 99
    if mode == "files":
        Path("unexpected.tmp").write_bytes(b"synthetic")
    if mode == "failure":
        value = failed_queue("main")
        code = 1
    if mode == "reject":
        value, code = {"version": 1, "error": "invalid_request"}, 2
    secret = bytes(b for unit in request["password"] for b in unit.to_bytes(2, "little")).decode("utf-16-le")
    if mode == "stderr_secret":
        os.write(2, secret.encode("utf-8"))
    if mode == "stdout_secret":
        value["extra"] = secret
    if mode == "stderr":
        os.write(2, b"synthetic_diagnostic")
    if mode == "flood":
        os.write(1, b"x" * 2_000_000)
    if mode == "flood_stderr":
        os.write(2, b"x" * 2_000_000)
        return 0
    encoded = json.dumps(value, separators=(",", ":")).encode()
    if mode == "duplicate":
        encoded = encoded.replace(b'"version":1', b'"version":1,"ver\\u0073ion":1', 1)
    if mode == "trailing":
        encoded += b"{}"
    if mode == "partial":
        encoded = encoded[:-1]
    if mode == "exit":
        code = 42
    if mode == "exit_mismatch":
        code = 1
    os.write(1, encoded)
    return code


if __name__ == "__main__":
    raise SystemExit(child(sys.argv[1], sys.argv[2:]))
