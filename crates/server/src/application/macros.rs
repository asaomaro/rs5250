//! Personal encrypted macro CRUD (`/api/macros`) and server-side secret resolution for playback.

use super::{
    Api, ApiError, decode_with_limit, json,
    settings::{SettingsRequest, limit, personal_scope, read, write},
};
use crate::{
    authority::Principal,
    settings::{Identifier, Label, MacroPayload, MacroSummary, SettingsError, SettingsStore},
};
use axum::{
    Extension, Router,
    extract::{Path, Request, State, rejection::PathRejection},
    http::StatusCode,
    middleware,
    response::Response,
    routing::{get, put},
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::{Zeroize, Zeroizing};

const MAX_MACRO_BODY: usize = 64 * 1024;
const MAX_RENAME_BODY: usize = 1024;
const MAX_MACRO_STEPS: usize = 128;
const MAX_STEP_FIELDS: usize = 128;

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/macros", get(list).post(create))
        .route("/macros/{id}", put(rename).delete(remove))
        .route_layer(middleware::from_fn_with_state(api.clone(), limit))
        .with_state(api)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenTarget {
    field: u16,
    row: u16,
    col: u16,
    len: u16,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepScreen {
    rows: u16,
    cols: u16,
    targets: Vec<ScreenTarget>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFieldValue {
    field: u16,
    value: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretFieldValue {
    field: u16,
    value: String,
}

impl Drop for SecretFieldValue {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepCursor {
    row: u16,
    col: u16,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredMacroStep {
    screen: StepScreen,
    fields: Vec<StepFieldValue>,
    #[serde(default)]
    secrets: Vec<SecretFieldValue>,
    #[serde(default)]
    prompt_fields: Vec<u16>,
    key: String,
    #[serde(default)]
    sys_req_text: Option<String>,
    cursor: StepCursor,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredMacro {
    #[serde(default)]
    incomplete: bool,
    created_at: u64,
    updated_at: u64,
    steps: Vec<StoredMacroStep>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicMacroStep {
    screen: StepScreen,
    fields: Vec<StepFieldValue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    secret_fields: Vec<u16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    prompt_fields: Vec<u16>,
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sys_req_text: Option<String>,
    cursor: StepCursor,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicMacro {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    incomplete: bool,
    has_secret: bool,
    created_at: u64,
    updated_at: u64,
    steps: Vec<PublicMacroStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateMacroStep {
    screen: StepScreen,
    #[serde(default)]
    fields: Vec<StepFieldValue>,
    #[serde(default)]
    plain_secrets: Vec<SecretFieldValue>,
    #[serde(default)]
    prompt_fields: Vec<u16>,
    key: String,
    #[serde(default)]
    sys_req_text: Option<String>,
    cursor: StepCursor,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateMacroForm {
    name: String,
    #[serde(default)]
    incomplete: bool,
    steps: Vec<CreateMacroStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameMacroForm {
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MacroListResponse {
    macros: Vec<PublicMacro>,
    can_store_secrets: bool,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn generate_macro_id() -> Result<Identifier, ApiError> {
    let mut bytes = [0u8; 8];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| ApiError::Unavailable)?;
    let mut raw = String::with_capacity(18);
    raw.push_str("m-");
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut raw, "{byte:02x}");
    }
    Identifier::new(&raw).map_err(|_| ApiError::Unavailable)
}

fn to_public(summary: &MacroSummary, stored: StoredMacro) -> PublicMacro {
    let mut has_secret = false;
    let steps = stored
        .steps
        .into_iter()
        .map(|step| {
            let secret_fields: Vec<u16> = step.secrets.iter().map(|s| s.field).collect();
            if !secret_fields.is_empty() {
                has_secret = true;
            }
            PublicMacroStep {
                screen: step.screen,
                fields: step.fields,
                secret_fields,
                prompt_fields: step.prompt_fields,
                key: step.key,
                sys_req_text: step.sys_req_text,
                cursor: step.cursor,
            }
        })
        .collect();
    PublicMacro {
        id: summary.id.as_str().to_string(),
        name: summary.label.as_str().to_string(),
        incomplete: stored.incomplete,
        has_secret,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
        steps,
    }
}

fn decode_stored(payload: &MacroPayload) -> Result<StoredMacro, ApiError> {
    serde_json::from_slice(payload.as_bytes()).map_err(|_| ApiError::Unavailable)
}

fn encode_stored(stored: &StoredMacro) -> Result<MacroPayload, ApiError> {
    let bytes = serde_json::to_vec(stored).map_err(|_| ApiError::BadRequest)?;
    MacroPayload::new(bytes).map_err(|e| ApiError::from(super::Error::from(e)))
}

fn validate_steps(steps: &[CreateMacroStep]) -> Result<(), ApiError> {
    if steps.is_empty() || steps.len() > MAX_MACRO_STEPS {
        return Err(ApiError::BadRequest);
    }
    for step in steps {
        if step.key.trim().is_empty() || step.key.len() > 64 {
            return Err(ApiError::BadRequest);
        }
        if step.screen.rows == 0 || step.screen.cols == 0 {
            return Err(ApiError::BadRequest);
        }
        if step.screen.targets.len() > MAX_STEP_FIELDS
            || step.fields.len() > MAX_STEP_FIELDS
            || step.plain_secrets.len() > MAX_STEP_FIELDS
            || step.prompt_fields.len() > MAX_STEP_FIELDS
        {
            return Err(ApiError::BadRequest);
        }
    }
    Ok(())
}

fn parse_id(raw: Result<Path<String>, PathRejection>) -> Result<Identifier, ApiError> {
    let Path(raw) = raw.map_err(|_| ApiError::BadRequest)?;
    Identifier::new(&raw).map_err(|_| ApiError::BadRequest)
}

async fn list(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
) -> Result<Response, ApiError> {
    read(&api, access, |_, store, actor| {
        let scope = personal_scope(actor);
        let can_store_secrets = store.has_key();
        let summaries: Vec<MacroSummary> = store
            .list_macros(actor, &scope)
            .map_err(super::Error::from)?
            .into_iter()
            .cloned()
            .collect();
        let mut macros = Vec::with_capacity(summaries.len());
        for summary in &summaries {
            let payload = match store.resolve_macro(actor, &scope, &summary.id) {
                Ok(payload) => payload,
                Err(SettingsError::MissingKey) => continue,
                Err(err) => return Err(super::Error::from(err).into()),
            };
            let stored = decode_stored(&payload)?;
            macros.push(to_public(summary, stored));
        }
        Ok(json(
            StatusCode::OK,
            MacroListResponse {
                macros,
                can_store_secrets,
            },
        ))
    })
    .await
}

async fn create(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    request: Request,
) -> Result<Response, ApiError> {
    let form: CreateMacroForm = decode_with_limit(request, MAX_MACRO_BODY).await?;
    let label = Label::new(form.name.trim()).map_err(|_| ApiError::BadRequest)?;
    validate_steps(&form.steps)?;
    let id = generate_macro_id()?;
    let now = now_millis();
    let stored = StoredMacro {
        incomplete: form.incomplete,
        created_at: now,
        updated_at: now,
        steps: form
            .steps
            .into_iter()
            .map(|step| StoredMacroStep {
                screen: step.screen,
                fields: step.fields,
                secrets: step.plain_secrets,
                prompt_fields: step.prompt_fields,
                key: step.key,
                sys_req_text: step.sys_req_text,
                cursor: step.cursor,
            })
            .collect(),
    };
    let has_secrets = stored.steps.iter().any(|step| !step.secrets.is_empty());
    let payload = encode_stored(&stored)?;
    let summary = MacroSummary { id, label };
    let target = Some(summary.id.as_str().to_owned());
    let public = to_public(&summary, stored);
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let scope = personal_scope(actor);
        let result = if has_secrets {
            store.save_macro(actor, &scope, summary, &payload)
        } else {
            store.save_plain_macro(actor, &scope, summary, &payload)
        };
        audit.record(
            actor,
            "macro.create",
            target,
            if result.is_ok() { "ok" } else { "error" },
        );
        let _ = result.map_err(super::Error::from)?;
        Ok(json(
            StatusCode::CREATED,
            serde_json::json!({ "macro": public }),
        ))
    })
    .await
}

async fn rename(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    id: Result<Path<String>, PathRejection>,
    request: Request,
) -> Result<Response, ApiError> {
    let id = parse_id(id)?;
    let form: RenameMacroForm = decode_with_limit(request, MAX_RENAME_BODY).await?;
    let label = Label::new(form.name.trim()).map_err(|_| ApiError::BadRequest)?;
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let scope = personal_scope(actor);
        let target = Some(id.as_str().to_owned());
        let outcome: Result<PublicMacro, ApiError> = (|| {
            let existing = store
                .resolve_macro(actor, &scope, &id)
                .map_err(super::Error::from)?;
            let mut stored = decode_stored(&existing)?;
            stored.updated_at = now_millis();
            let has_secrets = stored.steps.iter().any(|step| !step.secrets.is_empty());
            let payload = encode_stored(&stored)?;
            let summary = MacroSummary { id, label };
            let public = to_public(&summary, stored);
            let result = if has_secrets {
                store.save_macro(actor, &scope, summary, &payload)
            } else {
                store.save_plain_macro(actor, &scope, summary, &payload)
            };
            let _ = result.map_err(super::Error::from)?;
            Ok(public)
        })();
        audit.record(
            actor,
            "macro.rename",
            target,
            if outcome.is_ok() { "ok" } else { "error" },
        );
        let public = outcome?;
        Ok(json(StatusCode::OK, serde_json::json!({ "macro": public })))
    })
    .await
}

async fn remove(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    id: Result<Path<String>, PathRejection>,
) -> Result<Response, ApiError> {
    let id = parse_id(id)?;
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let scope = personal_scope(actor);
        let target = Some(id.as_str().to_owned());
        let result = store.remove_macro(actor, &scope, &id);
        audit.record(
            actor,
            "macro.delete",
            target,
            if result.is_ok() { "ok" } else { "error" },
        );
        let _ = result.map_err(super::Error::from)?;
        Ok(axum::response::IntoResponse::into_response(
            StatusCode::NO_CONTENT,
        ))
    })
    .await
}

/// Resolve an authorized secret field value for server-side macro playback without exposing it to the client.
pub(super) async fn resolve_secret_values(
    api: &Api,
    principal: &Principal,
    requests: Vec<(Identifier, usize, u16)>,
) -> Result<Vec<Zeroizing<String>>, ApiError> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let access = owner.admit(principal.clone())?;
    let authority = api.authority.clone();
    tokio::task::spawn_blocking(move || {
        let SettingsRequest {
            principal: caller,
            _slot,
        } = access;
        let store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
        let actor = authority.actor(&caller)?;
        let scope = personal_scope(&actor);
        resolve_secrets_from_store(&store, &actor, &scope, &requests)
    })
    .await
    .map_err(|_| ApiError::Unavailable)?
}

fn resolve_secrets_from_store(
    store: &SettingsStore,
    actor: &crate::settings::Actor,
    scope: &crate::settings::Scope,
    requests: &[(Identifier, usize, u16)],
) -> Result<Vec<Zeroizing<String>>, ApiError> {
    let mut out = Vec::with_capacity(requests.len());
    for (macro_id, step_index, field_index) in requests {
        let payload = store
            .resolve_macro(actor, scope, macro_id)
            .map_err(super::Error::from)?;
        let stored = decode_stored(&payload)?;
        let step = stored.steps.get(*step_index).ok_or(ApiError::BadRequest)?;
        let secret = step
            .secrets
            .iter()
            .find(|entry| entry.field == *field_index)
            .ok_or(ApiError::BadRequest)?;
        out.push(Zeroizing::new(secret.value.clone()));
    }
    Ok(out)
}
