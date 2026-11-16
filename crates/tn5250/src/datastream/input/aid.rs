//! PS5250::processAIDCode and DS5250::sendAid facts, native-display-input F95/F96/D42/D43.
//! Validation and immediate headers share the transaction and existing field serializer; no socket or retry belongs here.
use super::super::{
    DisplayConfig,
    effects::Effect,
    error::{DisplayError, DisplayResource, UnsupportedFeature},
    limits::DisplayLimits,
    reply,
    transaction::Transaction,
};
use super::{edit, validation};
use crate::{
    aid_keys::AidKey,
    model::Bytes,
    protocol::gds::{self, RecordHeaderFlags, RecordOptions},
    screen::{error::ScreenResource, field::Shift},
};

/// Header-only replies reserve their complete logical GDS before the existing builder allocates.
pub(super) fn header(
    trial: &mut Transaction,
    flag: u8,
    body: &[u8],
    limits: &DisplayLimits,
) -> Result<(), DisplayError> {
    let length = limits.checked_add(DisplayResource::ReplyBytes, 10, body.len())?;
    limits.check(DisplayResource::ReplyBytes, length)?;
    trial
        .effects
        .push_generated(limits, &mut trial.ledger, |ledger| {
            ledger.reserve(length)?;
            ledger.screen.charge(ScreenResource::Work, length)?;
            let flags = RecordHeaderFlags {
                atn: flag == 0x40,
                trq: flag == 2,
                hlp: flag == 1,
                ..Default::default()
            };
            let bytes = gds::build_record(0, body, RecordOptions { flags, flag2: 0 })
                .map_err(|_| DisplayError::ReplyCapacity)?;
            Ok(Effect::SendRecord(Bytes::from(bytes)))
        })
}
/// A notification has no editable payload and retains the independent error text and keyboard lock.
pub(super) fn operator(
    trial: &mut Transaction,
    code: u8,
    limits: &DisplayLimits,
) -> Result<(), DisplayError> {
    trial.frame.controls.error_mode = false;
    trial.frame.controls.error_help = true;
    header(trial, 1, &[0, code], limits)
}
/// AID checks run before queue/send; the returned boolean is actual cursor-footer processing, not acceptance.
pub(super) fn send(
    trial: &mut Transaction,
    key: AidKey,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(edit::Outcome, bool), DisplayError> {
    if key == AidKey::SysReq {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::SystemRequest,
        ));
    }
    if key == AidKey::Attn {
        header(trial, 0x40, &[], limits)?;
        return Ok((edit::Outcome::Accepted { completion: None }, false));
    }
    if key == AidKey::TestRequest {
        trial.frame.controls.keyboard_locked = true;
        header(trial, 2, &[], limits)?;
        return Ok((edit::Outcome::Accepted { completion: None }, false));
    }
    let code = key.code().ok_or(DisplayError::ReplyCapacity)?;
    let mut processed = false;
    if !matches!(key, AidKey::RecordBackspace | AidKey::Help | AidKey::Clear) {
        if let Some((id, _)) =
            edit::field_at(&trial.frame, trial.frame.controls.cursor, &mut trial.ledger)?
        {
            let spec = trial.frame.fields[id].spec;
            let refusal = if !validation::mandatory_fill(&trial.frame, id, &mut trial.ledger)? {
                Some(20)
            } else if spec.ffw.modified()
                // AID error32 concerns signed/adjusted fields, not the separate explicit exit bit (F101/D45).
                && (spec.ffw.shift() == Shift::SignedNumeric
                    || spec.ffw.right_adjust_zero_fill()
                    || spec.ffw.right_adjust_blank_fill())
                && !trial.frame.fields[id].exit_ready
                && !trial.frame.controls.field_exited
                && !spec.ffw.auto_enter()
            {
                Some(32)
            } else if !validation::modulus(&trial.frame, id, limits, &mut trial.ledger)? {
                Some(21)
            } else {
                None
            };
            if let Some(code) = refusal {
                let cursor = if matches!(code, 20 | 21) {
                    trial.frame.controls.cursor = spec.start;
                    Some(spec.start)
                } else {
                    None
                };
                return Ok((edit::Outcome::Operator { code, cursor }, false));
            }
        }
        if trial.frame.controls.master_mdt {
            for field in &trial.frame.fields {
                trial.ledger.screen.charge(ScreenResource::Work, 1)?;
                if !field.spec.ffw.bypass()
                    && field.spec.ffw.mandatory_enter()
                    && !field.spec.ffw.modified()
                {
                    let cursor = field.spec.start;
                    trial.frame.controls.cursor = cursor;
                    processed = true;
                    if !reply::soh_pf(code, trial.frame.controls.pf_keys) {
                        return Ok((
                            edit::Outcome::Operator {
                                code: 7,
                                cursor: Some(cursor),
                            },
                            true,
                        ));
                    }
                    break;
                }
            }
        }
    }
    trial.frame.controls.keyboard_locked = true;
    if trial.frame.controls.pending_read == 0 {
        trial.frame.controls.pending_aid = code;
    } else {
        reply::aid_reply(
            &mut trial.frame,
            code,
            config.ccsid,
            limits,
            &mut trial.ledger,
            &mut trial.effects,
        )?;
    }
    Ok((edit::Outcome::Accepted { completion: None }, processed))
}
