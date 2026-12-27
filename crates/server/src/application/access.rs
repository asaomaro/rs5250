use super::{Api, ApiError, decode, json, protect_headers};
use crate::{
    authority::{COOKIE_LIFETIME, Credential, CredentialKind, Error, LoginAttempt, Principal},
    settings::{Actor, Identifier},
};
use axum::{
    Extension, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use zeroize::Zeroizing;

const COOKIE_ATTRIBUTES: &str = "HttpOnly; SameSite=Strict; Path=/";

pub(super) struct Boundary {
    authority: String,
    origin: String,
    cookie_name: String,
}

impl Boundary {
    pub(super) fn new(address: SocketAddr) -> Self {
        Self {
            authority: address.to_string(),
            origin: format!("http://{address}"),
            // Browsers share cookie names across ports under the same hostname.
            cookie_name: format!("ts5250_session_{}", address.port()),
        }
    }
}

#[derive(Clone)]
pub(super) struct Access(Option<Principal>);

impl Access {
    pub(super) fn from_principal(principal: Principal) -> Self {
        Self(Some(principal))
    }

    pub(super) fn require(self) -> Result<Principal, ApiError> {
        self.0.ok_or(ApiError::Unauthorized)
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/access", get(current))
        .route("/access/sessions", post(login))
        .route("/access/sessions/current", delete(logout))
        .with_state(api)
}

pub(super) async fn check(State(api): State<Api>, request: Request, next: Next) -> Response {
    check_with_options(api, request, next, false).await
}

pub(super) async fn check_streamable_mcp(
    State(api): State<Api>,
    request: Request,
    next: Next,
) -> Response {
    check_with_options(api, request, next, true).await
}

async fn check_with_options(
    api: Api,
    mut request: Request,
    next: Next,
    allow_local_no_origin: bool,
) -> Response {
    let access = match check_inner(&api, &request, allow_local_no_origin) {
        Ok(access) => access,
        Err(error) => {
            let mut reply = error.into_response();
            protect_headers(&mut reply);
            return reply;
        }
    };
    request.extensions_mut().insert(access);
    let mut reply = next.run(request).await;
    protect_headers(&mut reply);
    reply
}

fn check_inner(
    api: &Api,
    request: &Request,
    allow_local_no_origin: bool,
) -> Result<Access, ApiError> {
    let headers = request.headers();
    let boundary = &api.boundary;
    let uri = request.uri();
    if one_header(headers, header::HOST).map_err(|_| ApiError::InvalidBoundary)?
        != Some(&boundary.authority)
        || uri
            .authority()
            .is_some_and(|origin| origin.as_str() != boundary.authority)
        || uri.scheme_str().is_some_and(|scheme| scheme != "http")
    {
        return Err(ApiError::InvalidBoundary);
    }
    let origin = one_header(headers, header::ORIGIN).map_err(|_| ApiError::InvalidBoundary)?;
    if origin.is_some_and(|origin| origin != boundary.origin) {
        return Err(ApiError::InvalidBoundary);
    }
    let credential = credentials(headers, &boundary.cookie_name)?;
    let (principal, bearer) = match (api.authority.local_principal(), credential) {
        (Some(_), Some((CredentialKind::Bearer, _))) => return Err(ApiError::Unauthorized),
        (Some(local), _) => (Some(local), false),
        (None, Some((kind, credential))) => match api.authority.authenticate(kind, &credential) {
            Ok(principal) => (Some(principal), kind == CredentialKind::Bearer),
            Err(Error::InvalidCredential) if kind == CredentialKind::Cookie => (None, false),
            Err(error) => return Err(error.into()),
        },
        (None, None) => (None, false),
    };
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    // Streamable HTTP `/mcp` allows non-browser loopback clients in local mode without an Origin header
    // (any mismatched Origin header is already rejected above).
    let local_streamable_mcp = allow_local_no_origin && api.authority.is_local();
    if !safe && origin.is_none() && !bearer && !local_streamable_mcp {
        return Err(ApiError::InvalidBoundary);
    }
    Ok(Access(principal))
}

pub(super) fn one_header(headers: &HeaderMap, name: HeaderName) -> Result<Option<&str>, ()> {
    let mut values = headers.get_all(name).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    value.to_str().map(Some).map_err(|_| ())
}

fn credentials(
    headers: &HeaderMap,
    cookie_name: &str,
) -> Result<Option<(CredentialKind, Credential)>, ApiError> {
    let authorization =
        one_header(headers, header::AUTHORIZATION).map_err(|_| ApiError::BadRequest)?;
    let mut session = None;
    for header in headers.get_all(header::COOKIE) {
        let value = header.to_str().map_err(|_| ApiError::BadRequest)?;
        for item in value.split(';').map(str::trim) {
            let Some((name, value)) = item.split_once('=') else {
                if item == cookie_name {
                    return Err(ApiError::BadRequest);
                }
                continue;
            };
            if name.trim() == cookie_name {
                if session.is_some() || authorization.is_some() || name != cookie_name {
                    return Err(ApiError::BadRequest);
                }
                session = Some(Credential::parse(value).map_err(|_| ApiError::BadRequest)?);
            }
        }
    }
    if let Some(value) = authorization {
        let (kind, proof) = value.split_once(' ').ok_or(ApiError::BadRequest)?;
        if !kind.eq_ignore_ascii_case("Bearer") {
            return Err(ApiError::BadRequest);
        }
        let proof = Credential::parse(proof).map_err(|_| ApiError::BadRequest)?;
        Ok(Some((CredentialKind::Bearer, proof)))
    } else {
        Ok(session.map(|value| (CredentialKind::Cookie, value)))
    }
}

#[derive(Serialize)]
struct Identity {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Identifier>,
    role: &'static str,
}

impl From<Actor> for Identity {
    fn from(actor: Actor) -> Self {
        let (id, role) = match actor {
            Actor::Local => (None, "local"),
            Actor::Administrator(id) => (Some(id), "administrator"),
            Actor::User(id) => (Some(id), "user"),
        };
        Self { id, role }
    }
}

#[derive(Serialize)]
struct AccessView {
    mode: &'static str,
    user: Option<Identity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_bearer: Option<bool>,
}

async fn current(State(api): State<Api>, Extension(access): Extension<Access>) -> Response {
    let mode = if api.authority.is_local() {
        "local"
    } else {
        "accounts"
    };
    let Some(principal) = access.0 else {
        return json(
            StatusCode::OK,
            AccessView {
                mode,
                user: None,
                has_bearer: None,
            },
        );
    };
    let actor = match api.authority.actor(&principal) {
        Ok(actor) => actor,
        Err(error) => return ApiError::from(error).into_response(),
    };
    let has_bearer = if api.authority.is_local() {
        None
    } else {
        api.authority.has_own_bearer(&principal).ok()
    };
    let reply = json(
        StatusCode::OK,
        AccessView {
            mode,
            user: Some(actor.into()),
            has_bearer,
        },
    );
    api.publish(&principal, reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignIn {
    id: Identifier,
    password: String,
}

async fn login(State(api): State<Api>, request: Request) -> Result<Response, ApiError> {
    if api.authority.is_local() {
        return Err(ApiError::Forbidden);
    }
    let SignIn { id, password } = decode(request).await?;
    let target_id = id.as_str().to_owned();
    let LoginAttempt { result, expired } = api
        .authority
        .login(id.clone(), Zeroizing::new(password.into_bytes()))
        .await;
    api.retire_grants(&expired);
    let login = match result {
        Ok(login) => login,
        Err(error) => {
            api.audit.record(
                &Actor::User(id),
                "auth.login.failed",
                Some(target_id),
                "error",
            );
            return Err(error.into());
        }
    };
    let actor = api.authority.actor(&login.principal)?;
    api.audit
        .record(&actor, "auth.login.success", Some(target_id), "ok");
    let value = login.credential.to_hex();
    let has_bearer = api.authority.has_own_bearer(&login.principal).ok();
    let mut reply = json(
        StatusCode::CREATED,
        AccessView {
            mode: "accounts",
            user: Some(actor.into()),
            has_bearer,
        },
    );
    reply.headers_mut().insert(
        header::SET_COOKIE,
        cookie(&api.boundary.cookie_name, &value, COOKIE_LIFETIME.as_secs())?,
    );
    Ok(api.publish(&login.principal, reply))
}

async fn logout(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let (complete, finished) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let result = retire(&api, &principal).await;
        let _ = complete.send(result);
    });
    finished.await.map_err(|_| ApiError::Unavailable)?
}

async fn retire(api: &Api, principal: &Principal) -> Result<Response, ApiError> {
    let actor = api.authority.actor(principal).ok();
    let change = api.authority.begin_logout(principal)?;
    let finished = api.finish_cookie(change, false).await;
    if let Some(actor) = &actor {
        api.audit.record(
            actor,
            "auth.logout",
            None,
            if finished.is_ok() { "ok" } else { "error" },
        );
    }
    finished?;
    // This reply acknowledges its own revocation with a fixed cookie deletion and no user data.
    let mut reply = StatusCode::NO_CONTENT.into_response();
    reply.headers_mut().insert(
        header::SET_COOKIE,
        cookie(&api.boundary.cookie_name, "", 0)?,
    );
    Ok(reply)
}

fn cookie(name: &str, value: &str, max_age: u64) -> Result<HeaderValue, ApiError> {
    let header = Zeroizing::new(format!(
        "{name}={value}; {COOKIE_ATTRIBUTES}; Max-Age={max_age}"
    ));
    let mut header = HeaderValue::from_str(&header).map_err(|_| ApiError::Unavailable)?;
    header.set_sensitive(true);
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authority::Authority,
        printer::{Prepared, Target},
        settings::{Authentication, Label, Scope, SettingsStore, initialize_accounts},
    };
    use std::{num::NonZeroU16, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time,
    };
    use ts5250_tn5250::{
        printer::{client::PrinterOutputPolicy, connection::PrinterOptions},
        protocol::gds::{RecordOptions, build_record},
        session::transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    };

    #[tokio::test]
    async fn login_reaping_expired_cookie_retires_its_claimed_printer_without_a_sweep() {
        let data = tempfile::tempdir().unwrap();
        let id = Identifier::new("root-fixture").unwrap();
        let password = "synthetic-expiry-password";
        let state = data.path().join("state");
        initialize_accounts(&state, id.clone(), password.as_bytes()).unwrap();
        let settings = SettingsStore::open(&state, Authentication::Authenticated, None).unwrap();
        let authority = Authority::authenticated(settings).unwrap();
        let actor = authority
            .login(id.clone(), Zeroizing::new(password.as_bytes().to_vec()))
            .await
            .result
            .unwrap()
            .principal;
        let api = Api::new(
            "127.0.0.1:49000".parse().unwrap(),
            authority,
            Default::default(),
            None,
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let transport = TransportConfig::prepare(
            "127.0.0.1",
            NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap(),
            TransportSecurity::Plaintext,
            ConnectTimeouts::default(),
        )
        .unwrap();
        let entry = api
            .printers
            .start(
                api.authority.clone(),
                actor,
                Prepared {
                    label: Label::new("Expiry fixture").unwrap(),
                    target: Target {
                        scope: Scope::Shared,
                        revision: 0,
                        session: id.clone(),
                    },
                    plan: (
                        transport,
                        PrinterOptions::new(37),
                        PrinterOutputPolicy::Capture,
                    ),
                    auto_pdf_directory: None,
                    auto_print_printer: None,
                    pdf_options: Default::default(),
                },
            )
            .unwrap();
        let (mut peer, _) = time::timeout(Duration::from_secs(2), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut status = [0x40; 62];
        status[6..10].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
        let mut startup = build_record(0, &status, RecordOptions::default()).unwrap();
        startup[4] = 0x90;
        peer.write_all(
            &[
                &[255, 253, 0, 255, 251, 0][..],
                startup.as_slice(),
                &[255, 239],
            ]
            .concat(),
        )
        .await
        .unwrap();
        let mut greeting = [0; 6];
        peer.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting, [255, 251, 0, 255, 253, 0]);
        time::timeout(Duration::from_secs(2), async {
            loop {
                let ready = entry
                    .snapshot(|summary| {
                        (
                            serde_json::to_value(summary).unwrap()["state"] == "ready",
                            true,
                        )
                    })
                    .unwrap();
                if ready {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        api.authority.expire_test_cookie(entry.creator());
        let request = Request::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(
                serde_json::json!({ "id": id, "password": password }).to_string(),
            ))
            .unwrap();
        let reply = login(State(api.clone()), request).await.unwrap();
        assert_eq!(reply.status(), StatusCode::CREATED);
        let count = time::timeout(Duration::from_secs(2), peer.read(&mut [0u8]))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(count, 0);
        entry.wait_closed().await;
        assert!(entry.snapshot(|_| ((), true)).is_err());
    }
}
