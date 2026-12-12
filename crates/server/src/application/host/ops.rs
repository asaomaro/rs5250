//! Request/response DTOs and operation handlers for `/api/host/*`.
use super::{
    Access, Api, ApiError, HostApiError, execute_host_op,
    settings::{self, HostSecurity, HostTarget},
};
use crate::settings::{Identifier, PlainSecret};
use axum::{
    Extension,
    extract::{Request, State},
    response::Response,
};
use serde::{Deserialize, Serialize};
use std::{num::NonZeroU16, time::Duration};
use ts5250_hostserver::{
    auth::{Credentials, Password, UserId},
    client::{Client, ClientConfig, PortSelection, Timeouts},
    handshake::{ReplyStatus, Service},
};
use zeroize::Zeroize;

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 60_000;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PortOverrides {
    mapper_port: Option<NonZeroU16>,
    signon_port: Option<NonZeroU16>,
    service_port: Option<NonZeroU16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HostCredentials {
    user: String,
    password: Option<String>,
    #[serde(default)]
    use_stored_credential: bool,
}

impl Drop for HostCredentials {
    fn drop(&mut self) {
        if let Some(password) = self.password.as_mut() {
            password.zeroize();
        }
    }
}

impl HostCredentials {
    pub(super) fn validate(&self) -> Result<bool, HostApiError> {
        if self.user.is_empty() {
            return Err(ApiError::BadRequest.into());
        }
        match (self.password.is_some(), self.use_stored_credential) {
            (true, false) => Ok(false),
            (false, true) => Ok(true),
            _ => Err(ApiError::BadRequest.into()),
        }
    }

    pub(super) fn into_credentials(
        mut self,
        stored: Option<PlainSecret>,
    ) -> Result<Credentials, HostApiError> {
        let user = UserId::new(&self.user).map_err(|_| ApiError::BadRequest)?;
        let raw_password = match (self.password.take(), self.use_stored_credential, stored) {
            (Some(password), false, None) => password,
            (None, true, Some(secret)) => std::str::from_utf8(secret.as_bytes())
                .map_err(|_| ApiError::Unavailable)?
                .to_owned(),
            _ => return Err(ApiError::BadRequest.into()),
        };
        let password = Password::new(raw_password).map_err(|_| ApiError::BadRequest)?;
        Ok(Credentials::new(user, password))
    }
}

pub(super) fn resolve_timeout(timeout_ms: Option<u64>) -> Result<Duration, HostApiError> {
    let ms = timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    if ms == 0 || ms > MAX_TIMEOUT_MS {
        return Err(ApiError::BadRequest.into());
    }
    Ok(Duration::from_millis(ms))
}

pub(super) fn build_client(
    target: &HostTarget,
    ports: Option<&PortOverrides>,
    service: Option<Service>,
    timeout: Duration,
) -> Result<Client, HostApiError> {
    if service.is_none() && ports.is_some_and(|p| p.service_port.is_some()) {
        return Err(ApiError::BadRequest.into());
    }
    let mut config = match &target.security {
        HostSecurity::Plaintext => ClientConfig::plaintext(target.host.clone()),
        HostSecurity::Tls(trust) => ClientConfig::tls(target.host.clone(), trust.clone())?,
    };
    if let Some(ports) = ports {
        if let Some(mapper) = ports.mapper_port {
            config = config.with_mapper_port(mapper);
        }
        if let Some(signon) = ports.signon_port {
            config = config.with_signon_port(PortSelection::Explicit(signon));
        }
        if let (Some(svc), Some(port)) = (service, ports.service_port) {
            config = config.with_service_port(svc, PortSelection::Explicit(port));
        }
    }
    let close = timeout.min(Duration::from_secs(5));
    let timeouts = Timeouts::new(timeout, timeout, timeout, timeout, timeout, timeout, close)?;
    config = config.with_timeouts(timeouts);
    Ok(Client::prepare(config)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttributesRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
}

#[derive(Serialize)]
struct AttributesResponse {
    server_version: Option<u32>,
    server_level: Option<u16>,
    password_level: Option<u8>,
    mfa: Option<bool>,
}

pub(in crate::application) async fn attributes(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &AttributesRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            if req.ports.as_ref().is_some_and(|p| p.service_port.is_some()) {
                return Err(ApiError::BadRequest.into());
            }
            Ok((req.system.clone(), req.selection.clone(), false))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let client = build_client(&target, req.ports.as_ref(), None, timeout)?;
            let reply = client.attributes().await?;
            if let ReplyStatus::HostFailure(code) = reply.status() {
                return Err(HostApiError::Host {
                    status: axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                    code: "HOST_REJECTED",
                    message: "ホストサービスが属性取得を拒否しました",
                    kind: "host_rejected",
                    phase: "attributes",
                    delivery: "reply_received",
                    host_return_code: Some(code),
                });
            }
            Ok(AttributesResponse {
                server_version: reply.version(),
                server_level: reply.server_level(),
                password_level: reply.password_level(),
                mfa: reply.mfa(),
            })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignonVerifyRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
}

#[derive(Serialize)]
struct SignonVerifyResponse {
    authenticated: bool,
    server_ccsid: Option<u32>,
    password_expiration_warning_days: Option<i32>,
    has_current_signon_date: bool,
    has_last_signon_date: bool,
    has_password_expiration_date: bool,
}

pub(in crate::application) async fn signon_verify(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SignonVerifyRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            if req.ports.as_ref().is_some_and(|p| p.service_port.is_some()) {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let client = build_client(&target, req.ports.as_ref(), None, timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let reply = client.verify_signon(credentials, None).await?;
            if let ReplyStatus::HostFailure(code) = reply.status() {
                return Err(HostApiError::Host {
                    status: axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                    code: "HOST_REJECTED",
                    message: "ホストサービスがサインオン検証を拒否しました",
                    kind: "host_rejected",
                    phase: "authenticate",
                    delivery: "reply_received",
                    host_return_code: Some(code),
                });
            }
            Ok(SignonVerifyResponse {
                authenticated: true,
                server_ccsid: reply.server_ccsid(),
                password_expiration_warning_days: reply.warning(),
                // Never expose raw CP1106/1107/1108 bytes or truncate unknown trailing bytes.
                has_current_signon_date: reply.date_1106().is_some(),
                has_last_signon_date: reply.date_1107().is_some(),
                has_password_expiration_date: reply.date_1108().is_some(),
            })
        },
    )
    .await
}
