"""Admit only the compiled native probe's fixed receipt, independently of its serializer.

The owner is hostserver_program_probe/{scenario,queue,lists,spool,ifs,data_queue,ddm}.rs and support/mod.rs
(child05 T5). This intentionally has no generic native value or old Node JSON codec.
"""
import json

INPUT_LIMIT = 1_048_576
OUTPUT_LIMIT = 65_536
CLIENT_ERRORS = frozenset("invalid_config resolve connect tls timeout unexpected_eof invalid_frame correlation_mismatch limit allocation entropy unsupported_capability host_rejected closed".split())
PHASES = frozenset("prepare dns mapper tcp tls attributes seed authenticate exchange database_open database_attributes database_exchange command_attributes command program definition queue pcml close".split())
DELIVERIES = frozenset("not_sent possibly_sent reply_received".split())
PROGRAM_ERRORS = frozenset("invalid_definition invalid_pcml invalid_xml unsupported_xml invalid_frame unexpected_reply invalid_record invalid_diagnostic unsupported invalid_limit limit overflow allocation_failed invalid_name invalid_procedure unsupported_ccsid invalid_text invalid_value invalid_width invalid_decimal precision_overflow unsupported_capability invalid_parameter invalid_pass_mode invalid_compression output_too_small".split())
TYPED = frozenset("not_interpreted input_rejected conversation_failed host_refusal ok interpretation_rejected api_refusal comparison_mismatch expected_host_refusal".split())
QUEUE_TYPED = TYPED | frozenset("absent_confirmed preexisting absence_unconfirmed".split())
STEP_KEYS = frozenset("step ok wire_return_code typed disposition delivery api_provided api_available errno cached failure".split())
QUEUE_KEYS = STEP_KEYS | frozenset("cycle empty partial key_usable elapsed_ms".split())
READ_STEPS = tuple("job_before existence job_after pcml_job service_first service_second pcml_first pcml_second definition defined_command job_final".split())
CYCLE_STEPS = tuple("send same same_again old any_empty first_same remove empty_after_remove".split())
QUEUE_MAIN = tuple((label, None) for label in ("job_before", "absence_before_create", "create", "post_create_job")) + tuple((label, cycle) for cycle in range(3) for label in CYCLE_STEPS) + (("wait_empty", None),)
CLEANUP_STEPS = ("pre_cleanup_job", "delete", "absence_after_delete")
CLEANUP_REASONS = frozenset("not_created preexisting absence_unconfirmed create_unconfirmed post_create_job_unconfirmed conversation_closed pre_cleanup_job_unconfirmed delete_unconfirmed completed".split())


class InvalidReceipt(ValueError):
    """A payload-free refusal: never attach the rejected value or parser exception."""


def require(condition):
    """Keep all validator failures fixed even when input strings are secrets."""
    if not condition:
        raise InvalidReceipt("invalid_receipt")


def keys(value, expected):
    """Close every object, including nested errors; Python bool is not an integer here."""
    require(type(value) is dict and value.keys() == set(expected))


def integer(value, low, high):
    """Reject JSON floats and booleans rather than coercing them to metadata integers."""
    require(type(value) is int and low <= value <= high)


def boolean(value):
    require(type(value) is bool)


def choice(value, allowed):
    require(type(value) is str and value in allowed)


def nullable_integer(value, low, high):
    if value is not None:
        integer(value, low, high)


def failure(value, program=False):
    """Program preflight codes and existing client failures are distinct fixed surfaces."""
    if value is None:
        return
    require(type(value) is dict)
    if program and value.keys() == {"error"}:
        choice(value["error"], PROGRAM_ERRORS)
        return
    keys(value, ("error", "phase", "delivery", "closed", "host_return_code"))
    choice(value["error"], CLIENT_ERRORS)
    choice(value["phase"], PHASES)
    choice(value["delivery"], DELIVERIES)
    require(value["closed"] is True)
    nullable_integer(value["host_return_code"], 0, (1 << 32) - 1)


def close(value):
    """Normal local close neither acknowledges remote job termination nor hides main failure."""
    keys(value, ("attempted", "ok", "failure"))
    boolean(value["attempted"])
    boolean(value["ok"])
    failure(value["failure"])
    if not value["attempted"]:
        require(not value["ok"] and value["failure"] is None)
    elif value["ok"]:
        require(value["failure"] is None)
    else:
        require(value["failure"] is not None)


def step(value, queue):
    """Only classifications and bounded scalar metadata leave the process; no raw body or digest."""
    keys(value, QUEUE_KEYS if queue else STEP_KEYS)
    boolean(value["ok"])
    boolean(value["cached"])
    nullable_integer(value["wire_return_code"], 0, 65535)
    for field in ("api_provided", "api_available"):
        nullable_integer(value[field], 0, (1 << 32) - 1)
    nullable_integer(value["errno"], -(1 << 31), (1 << 31) - 1)
    choice(value["typed"], QUEUE_TYPED if queue else TYPED)
    choice(value["disposition"], ("ready", "closed"))
    choice(value["delivery"], DELIVERIES)
    failure(value["failure"], program=True)
    if value["typed"] == "expected_host_refusal":
        require(not queue and value["step"] == "defined_command" and value["ok"] and value["cached"])
    if value["ok"]:
        require(value["disposition"] == "ready" and value["delivery"] == "reply_received")
        if not queue and value["step"] == "defined_command":
            require(value["typed"] == "expected_host_refusal" and value["cached"])
            require(value["wire_return_code"] is not None and value["wire_return_code"] != 0)
        elif value["typed"] == "absent_confirmed" and queue:
            require(value["wire_return_code"] is not None and value["wire_return_code"] != 0)
        else:
            require(value["typed"] == "ok" and value["wire_return_code"] == 0)
        require(value["failure"] is None and value["api_available"] in (None, 0))
    if queue:
        nullable_integer(value["cycle"], 0, 2)
        for field in ("empty", "partial", "key_usable"):
            if value[field] is not None:
                boolean(value[field])
        nullable_integer(value["elapsed_ms"], 0, (1 << 64) - 1)
        if value["empty"] is True:
            require(value["partial"] is None and value["key_usable"] is None)
        require(value["cached"] is False)
        if value["ok"] and value["step"] in ("same", "same_again", "old", "first_same", "remove"):
            require(value["empty"] is False and value["partial"] is False)
            require(value["key_usable"] is (value["step"] != "remove"))
        if value["ok"] and value["step"] in ("any_empty", "empty_after_remove", "wait_empty"):
            require(value["empty"] is True)
        if value["step"] == "wait_empty" and value["ok"]:
            require(value["empty"] is True and type(value["elapsed_ms"]) is int and 900 <= value["elapsed_ms"] <= 6000)


def _prefix(rows, names):
    """A complete failing step terminates a sequence, but successful finally steps may follow main failure."""
    require(len(rows) <= len(names))
    require(all(row["step"] == names[index] for index, row in enumerate(rows)))
    require(all(row["ok"] for row in rows[:-1]))
    if rows and len(rows) < len(names):
        require(rows[-1]["ok"] is False)


def validate(value, scenario):
    """Return a checked receipt without copying or inventing host content, completion or cleanup."""
    queue = scenario == "queue"
    require(scenario in ("read_only", "queue"))
    keys(value, ("version", "scenario", "ok", "steps", "close", "failure", *(('ownership', 'cleanup') if queue else ('comparisons',))))
    require(type(value["version"]) is int and value["version"] == 1 and value["scenario"] == scenario)
    boolean(value["ok"])
    require(type(value["steps"]) is list and len(value["steps"]) <= (32 if queue else 11))
    close(value["close"])
    failure(value["failure"])
    for row in value["steps"]:
        step(row, queue)
    rows = value["steps"]
    if value["failure"] is not None:
        require(not rows and not value["ok"] and not value["close"]["attempted"])
    elif not rows:
        require(False)
    if not queue:
        keys(value["comparisons"], ("job_equal", "getters_equal"))
        for flag in value["comparisons"].values():
            boolean(flag)
        _prefix(rows, READ_STEPS)
        completed = len(rows) == 11 and all(row["ok"] for row in rows) and all(value["comparisons"].values())
        require(value["ok"] == (completed and value["close"]["ok"]))
        if value["ok"]:
            require(rows[9]["cached"] is True and value["failure"] is None)
        return value
    ownership, cleanup = value["ownership"], value["cleanup"]
    keys(ownership, ("creation", "job", "remote_unknown"))
    choice(ownership["creation"], ("not_created", "unconfirmed", "confirmed"))
    choice(ownership["job"], ("unconfirmed", "mismatch", "matched"))
    boolean(ownership["remote_unknown"])
    keys(cleanup, ("attempted", "job_checked", "ok", "deleted", "absence_confirmed", "reason"))
    for key in ("attempted", "job_checked", "ok", "deleted", "absence_confirmed"):
        boolean(cleanup[key])
    choice(cleanup["reason"], CLEANUP_REASONS)
    require(cleanup["ok"] == cleanup["absence_confirmed"])
    require(not cleanup["absence_confirmed"] or cleanup["deleted"])
    require(not cleanup["deleted"] or cleanup["attempted"])
    require(not cleanup["attempted"] or cleanup["job_checked"])
    require(ownership["remote_unknown"] == (ownership["creation"] == "unconfirmed" or (ownership["creation"] == "confirmed" and not cleanup["absence_confirmed"])))
    split = next((index for index, row in enumerate(rows) if row["step"] in CLEANUP_STEPS), len(rows))
    main, final = rows[:split], rows[split:]
    if main and main[0]["step"] == "admission":
        require(len(main) == 1 and not main[0]["ok"] and main[0]["cycle"] is None)
    else:
        _prefix(main, tuple(label for label, _ in QUEUE_MAIN))
        require(all(row["cycle"] == QUEUE_MAIN[index][1] for index, row in enumerate(main)))
    _prefix(final, CLEANUP_STEPS)
    require(all(row["cycle"] is None for row in final))
    require(cleanup["job_checked"] == bool(final))
    require(cleanup["attempted"] == (len(final) >= 2))
    require(cleanup["deleted"] == (len(final) >= 2 and final[1]["ok"]))
    require(cleanup["absence_confirmed"] == (len(final) == 3 and final[2]["ok"] and final[2]["typed"] == "absent_confirmed"))
    if cleanup["job_checked"]:
        require(ownership["creation"] == "confirmed" and len(main) >= 4 and main[3]["ok"])
    if cleanup["ok"]:
        require(cleanup["reason"] == "completed" and ownership["job"] == "matched")
    else:
        require(cleanup["reason"] != "completed")
    if ownership["creation"] != "confirmed":
        require(not final and not cleanup["attempted"] and not cleanup["ok"] and ownership["job"] == "unconfirmed")
        if ownership["creation"] == "unconfirmed":
            require(len(main) == 3 and main[2]["step"] == "create" and not main[2]["ok"])
            require(cleanup["reason"] == "create_unconfirmed")
        else:
            require(len(main) <= 3 and cleanup["reason"] in ("not_created", "preexisting", "absence_unconfirmed"))
            require(not any(row["step"] == "create" and row["ok"] for row in main))
    else:
        require(len(main) >= 4 and main[2]["step"] == "create" and main[2]["ok"])
        if not main[3]["ok"]:
            require(not final and cleanup["reason"] == "post_create_job_unconfirmed")
        elif not final:
            require(cleanup["reason"] == "conversation_closed" and main[-1]["disposition"] == "closed")
        elif not final[0]["ok"]:
            require(cleanup["reason"] == "pre_cleanup_job_unconfirmed" and ownership["job"] != "matched")
        elif not cleanup["deleted"]:
            require(cleanup["reason"] == "delete_unconfirmed")
        elif not cleanup["absence_confirmed"]:
            require(cleanup["reason"] == "absence_unconfirmed")
        if ownership["job"] == "matched":
            require(main[3]["ok"])
    if not rows:
        require(ownership == {"creation": "not_created", "job": "unconfirmed", "remote_unknown": False})
        require(cleanup["reason"] == "not_created")
    completed = len(main) == 29 and all(row["ok"] for row in main)
    require(value["ok"] == (completed and cleanup["ok"] and value["close"]["ok"]))
    return value


def _unique(pairs):
    """Decoded member identity also catches escaped duplicate names."""
    out = {}
    for key, value in pairs:
        require(key not in out)
        out[key] = value
    return out


def _int(text):
    require(len(text) <= 21 and text != "-0")
    return int(text)


def _no_float(_):
    raise InvalidReceipt("invalid_receipt")


def decode_document(raw):
    """One UTF8 JSON document with the common native receipt admission limits."""
    require(type(raw) in (bytes, bytearray) and len(raw) <= OUTPUT_LIMIT)
    try:
        return json.loads(
            raw.decode("utf-8"), object_pairs_hook=_unique, parse_int=_int,
            parse_float=_no_float, parse_constant=_no_float,
        )
    except (ValueError, TypeError, KeyError, RecursionError, UnicodeError):
        raise InvalidReceipt("invalid_receipt") from None


LIST_STEPS = (("object", 1), ("pages", 2), ("profile", 1), ("current_job", 1), ("empty", 0))
LIST_FAILURES = ("operation", "program_refused", "api_refused", "invalid_response", "work_limit")


def validate_lists(value):
    """The native list probe reports metadata only and stops at its first unsuccessful case."""
    keys(value, ("version", "scenario", "ok", "steps", "close", "failure"))
    require(type(value["version"]) is int and value["version"] == 1 and value["scenario"] == "lists")
    boolean(value["ok"])
    steps = value["steps"]
    require(type(steps) is list and len(steps) <= len(LIST_STEPS))
    for index, row in enumerate(steps):
        label, maximum = LIST_STEPS[index]
        keys(row, ("step", "ok", "entries", "completion", "cleanup", "ready", "failure"))
        require(row["step"] == label)
        boolean(row["ok"])
        integer(row["entries"], 0, max(1, maximum))
        choice(row["completion"], ("complete", "max_entries", "failed"))
        choice(row["cleanup"], ("no_list", "acknowledged", "failed", "unknown"))
        boolean(row["ready"])
        failure_row = row["failure"]
        if row["completion"] == "failed":
            keys(failure_row, ("kind", "delivery", "wire_return_code"))
            choice(failure_row["kind"], LIST_FAILURES)
            choice(failure_row["delivery"], DELIVERIES)
            nullable_integer(failure_row["wire_return_code"], 0, (1 << 16) - 1)
            if failure_row["wire_return_code"] is not None:
                require(failure_row["delivery"] == "reply_received")
        else:
            require(failure_row is None)
        if row["ok"]:
            require(row["entries"] == maximum and row["ready"] and row["cleanup"] == "acknowledged")
            allowed = ("complete", "max_entries") if label == "pages" else ("complete",)
            choice(row["completion"], allowed)
        else:
            require(index == len(steps) - 1)

    close = value["close"]
    if close is not None:
        boolean(close)
        require(len(steps) == len(LIST_STEPS) and all(row["ok"] for row in steps))
    if not steps or close is False:
        require(value["failure"] is not None)
        failure(value["failure"])
    else:
        require(value["failure"] is None)
    if close is None:
        require(not steps or not steps[-1]["ok"])
    require(value["ok"] is (close is True))
    return value


SPOOL_STEPS = tuple(
    "command_open own_list command_closed print_open scs_attributes no_waiting_message "
    "eof spool_closed scs_decoded print_closed".split()
)
PRINT_FAILURES = frozenset("input conversation invalid_response host_refused unexpected_return_code work_limit".split())
SPOOL_FAILURES = (
    {"unavailable"}, {"unconfirmed_list", "scope_unavailable"}, {"local_close"},
    PRINT_FAILURES | {"unavailable"}, PRINT_FAILURES | {"scs_unavailable"},
    PRINT_FAILURES | {"waiting_message"}, PRINT_FAILURES, PRINT_FAILURES | {"unconfirmed_spool_close"},
    {"scs_unavailable", "scs_decode"}, {"local_close"},
)


def validate_spool(value):
    """Recognize only confirmed stage prefixes and payload-free failure metadata."""
    keys(value, ("version", "scenario", "ok", "steps", "body_size", "failure"))
    require(type(value["version"]) is int and value["version"] == 1 and value["scenario"] == "spool")
    boolean(value["ok"])
    steps = value["steps"]
    require(type(steps) is list and steps == list(SPOOL_STEPS[:len(steps)]))
    if len(steps) >= 7:
        choice(value["body_size"], ("empty", "up_to_4_kib", "over_4_kib"))
    else:
        require(value["body_size"] is None)
    if len(steps) == len(SPOOL_STEPS):
        require(value["ok"] and value["failure"] is None and value["body_size"] != "empty")
        return value
    require(not value["ok"])
    report = value["failure"]
    keys(report, ("step", "kind", "delivery", "return_code"))
    require(report["step"] == SPOOL_STEPS[len(steps)])
    choice(report["kind"], SPOOL_FAILURES[len(steps)])
    if report["kind"] in PRINT_FAILURES:
        choice(report["delivery"], DELIVERIES)
    else:
        require(report["delivery"] is None)
    if report["kind"] in ("host_refused", "unexpected_return_code"):
        integer(report["return_code"], 1, 65535)
        require(report["delivery"] == "reply_received")
    else:
        require(report["return_code"] is None)
    return value


IFS_STEPS = tuple(
    "file_open home_directory directory_pages absent_stat absent_open fixture_scope "
    "body_eof content_ccsid text_decoded handle_closed file_closed".split()
)
IFS_FAILURES = (
    "unavailable", "scope_unavailable", "page_unconfirmed", "absent_unconfirmed",
    "absent_unconfirmed", "scope_unavailable", "body_unconfirmed", "tag_unconfirmed",
    "text_unconfirmed", "handle_close_unconfirmed", "local_close",
)


DATA_QUEUE_STEPS = ("data_queue_open", "absent_attributes", "absent_peek", "data_queue_closed")
DATA_QUEUE_FAILURES = ("unavailable", "absence_unconfirmed", "absence_unconfirmed", "local_close")


DDM_STEPS = ("ddm_authenticated", "ddm_closed")
DDM_FAILURES = ("unavailable", "local_close")


def validate_stage_prefix(value, scenario, expected_steps, failures):
    """Read-only receipts use only the confirmed stage prefix and its fixed failure value."""
    keys(value, ("version", "scenario", "ok", "steps", "failure"))
    require(type(value["version"]) is int and value["version"] == 1 and value["scenario"] == scenario)
    boolean(value["ok"])
    steps = value["steps"]
    require(type(steps) is list and steps == list(expected_steps[:len(steps)]))
    if len(steps) == len(expected_steps):
        require(value["ok"] and value["failure"] is None)
        return value
    require(not value["ok"])
    failure = value["failure"]
    keys(failure, ("step", "kind"))
    require(failure["step"] == expected_steps[len(steps)])
    require(failure["kind"] == failures[len(steps)])
    return value


def decode(raw, scenario):
    """Validate the decoded document for the selected native Program scenario."""
    try:
        value = decode_document(raw)
        if scenario == "lists":
            return validate_lists(value)
        if scenario == "spool":
            return validate_spool(value)
        if scenario == "ifs":
            return validate_stage_prefix(value, scenario, IFS_STEPS, IFS_FAILURES)
        if scenario == "data_queue":
            return validate_stage_prefix(value, scenario, DATA_QUEUE_STEPS, DATA_QUEUE_FAILURES)
        if scenario == "ddm":
            return validate_stage_prefix(value, scenario, DDM_STEPS, DDM_FAILURES)
        return validate(value, scenario)
    except (ValueError, TypeError, KeyError, RecursionError):
        raise InvalidReceipt("invalid_receipt") from None
