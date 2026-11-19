"""Validate the fixed native SQL probe receipt before publication."""

from hostserver_program import contract as common

InvalidReceipt = common.InvalidReceipt

SCENARIOS = ("read_only", "lob", "transaction", "cancel")
COUNTS = {"read_only": 3, "lob": 3, "transaction": 14, "cancel": 2}
SQL_ERRORS = frozenset(
    """
    invalid_frame unexpected_reply unsupported_compression invalid_input invalid_length overflow
    limit allocation unsupported_type unsupported_ccsid invalid_value mapping_error
    unsupported_capability stale_resource cancel_not_active cancel_already_requested wrong_owner
    busy closed internal output_too_small precision_overflow sql_rejected unsupported_negotiation
    unclassified_sql fixture_mismatch
    """.split()
)
TRANSACTION_STEPS = (
    "creation_confirmed", "commit_acknowledged", "rollback_acknowledged",
    "settings_confirmed", "drop_acknowledged", "absence_confirmed",
)
# DECLARE and DROP can be acknowledged one count earlier when statement cleanup fails.
TRANSACTION_RECEIPT_COUNTS = (1, 4, 8, 11, 12, 14)
CANCEL_KEYS = (
    "baseline_completed", "request_acknowledged", "request_delivery", "target",
    "control_closed", "control_close_failed", "control_end_job",
)
BASE_KEYS = ("version", "scenario", "ok", "failure", "sql_operations")


def failure(value):
    common.require(type(value) is dict)
    if "host_return_code" in value:
        common.failure(value)
        return
    if "delivery" in value:
        common.keys(value, ("error", "phase", "delivery", "closed"))
        common.choice(value["delivery"], common.DELIVERIES)
        common.boolean(value["closed"])
    else:
        common.keys(value, ("error", "phase"))
    common.choice(value["error"], SQL_ERRORS | common.CLIENT_ERRORS)
    common.choice(value["phase"], common.PHASES)


def transaction(value, count, ok):
    common.keys(value, (*TRANSACTION_STEPS, "rows_after_rollback", "remote_unknown"))
    for key in (*TRANSACTION_STEPS, "remote_unknown"):
        common.boolean(value[key])
    for step, completed_at in zip(TRANSACTION_STEPS, TRANSACTION_RECEIPT_COUNTS):
        if (step, count) in (("creation_confirmed", 0), ("drop_acknowledged", 12)):
            continue
        common.require(value[step] == (count >= completed_at))
    remaining = value["rows_after_rollback"]
    if count >= 9:
        common.integer(remaining, 1, 2)
    else:
        common.require(remaining is None)
    if not value["creation_confirmed"]:
        common.require(count == 0)
    else:
        common.require(value["remote_unknown"] == (not value["absence_confirmed"]))
    if ok:
        common.require(value["absence_confirmed"] and not value["remote_unknown"])


def cancel(value, count, ok):
    common.keys(value, CANCEL_KEYS)
    for key in ("baseline_completed", "request_acknowledged", "control_closed", "control_close_failed"):
        common.boolean(value[key])
    common.choice(value["request_delivery"], common.DELIVERIES)
    common.choice(value["control_end_job"], common.DELIVERIES - {"reply_received"})
    common.choice(value["target"], ("not_started", "completed", "rejected", "unknown"))
    common.require(value["baseline_completed"] == (count >= 1))
    common.require((value["target"] == "completed") == (count == 2))
    if value["target"] != "not_started" or value["control_closed"]:
        common.require(value["baseline_completed"])
    if value["request_acknowledged"]:
        common.require(value["request_delivery"] == "reply_received")
    if value["request_delivery"] != "not_sent" or value["control_close_failed"]:
        common.require(value["control_closed"])
    if value["control_end_job"] != "not_sent":
        common.require(value["request_acknowledged"] and value["control_closed"])
    if ok:
        common.require(value["request_acknowledged"] and value["control_closed"])
        common.require(not value["control_close_failed"] and value["control_end_job"] == "possibly_sent")
        common.require(value["target"] == "completed")


def decode(raw, scenario):
    common.choice(scenario, SCENARIOS)
    document = common.decode_document(raw)
    details = (scenario,) if scenario in ("transaction", "cancel") else ()
    common.keys(document, (*BASE_KEYS, *details))
    common.integer(document["version"], 1, 1)
    common.choice(document["scenario"], (scenario,))
    common.boolean(document["ok"])
    count = document["sql_operations"]
    common.integer(count, 0, COUNTS[scenario])
    problem = document["failure"]
    if document["ok"]:
        common.require(count == COUNTS[scenario] and problem is None)
    else:
        failure(problem)
    if scenario == "transaction":
        transaction(document[scenario], count, document["ok"])
    elif scenario == "cancel":
        cancel(document[scenario], count, document["ok"])
    return document
