use super::{Api, ApiError, access::Access, commit_label, decode, decode_with_limit, json};
use crate::{
    authority::Principal,
    printer,
    settings::{
        Actor, Appearance, Configuration, CredentialInput, DisplaySpec, Endpoint, Identifier,
        Label, PlainSecret, PrinterPolicy, SavedAssociation, Scope, Security, Session, SessionKind,
        SettingsStore, System, Theme,
    },
    terminal::{ConnectPlan, TerminalPlan},
};
use axum::{
    Extension, Router,
    extract::{
        Path, Query, Request, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use ts5250_hostserver::{
    auth::{Credentials as HostCredentials, Password as HostPassword, PasswordLevel, Seed as HostSeed, UserId as HostUserId, password_substitute},
    client as hostserver,
};
use ts5250_tn3270::client as tn3270;
use ts5250_tn5250::{
    datastream::DisplayConfig,
    printer::{client::PrinterOutputPolicy, connection::PrinterOptions},
    session::{
        auth::{AuthError, AuthFuture, AuthProvider, AuthResponse, Authentication, SubstituteKind},
        config::DisplayOptions,
        transport::{ConnectTimeouts, TlsTrust, TransportConfig, TransportSecurity},
    },
    terminal_type::ScreenSize,
};
use ts5250_vt::client as vt;

const MAX_CONFIG_BODY: usize = 4 * 1024 * 1024;
const SETTINGS_OPERATIONS: usize = 4;

/// Resolve TN5250 NEW-ENVIRON device attributes (`KBDTYPE`, `CODEPAGE`, `CHARSET`) for a CCSID.
/// Mirrors `ts5250_base::device_env::device_env_for` so `ts5250-server` does not need a direct
/// `ts5250-base` dependency in `Cargo.toml`.
fn tn5250_device_env(ccsid: u32, katakana_variant: Option<&str>) -> Option<(&'static str, u32, u32)> {
    let (kbd_type, code_page, char_set) = match ccsid {
        37 => ("USB", 37, 697),
        273 => ("AGB", 273, 697),
        930 | 5026 => ("JKB", 290, 1172),
        939 => ("JPB", 1027, 1172),
        5035 | 931 => ("JEB", 1027, 1172),
        1399 => ("JPE", 1027, 32000),
        _ => return None,
    };
    let char_set = if ccsid == 930 && matches!(katakana_variant, Some("katakana")) {
        332
    } else {
        char_set
    };
    Some((kbd_type, code_page, char_set))
}

#[derive(Clone)]
pub(crate) struct HostTrust {
    tn5250: TlsTrust,
    tn3270: tn3270::TlsTrust,
    vt: vt::TlsTrust,
    hostserver: hostserver::TlsTrust,
    extra_ca_der: Option<Arc<[u8]>>,
}

impl HostTrust {
    pub(crate) fn from_der(der: &[u8]) -> Option<Self> {
        let certificates = &[der];
        Some(Self {
            tn5250: TlsTrust::from_der(certificates).ok()?,
            tn3270: tn3270::TlsTrust::from_der(certificates).ok()?,
            vt: vt::TlsTrust::from_der(certificates).ok()?,
            hostserver: hostserver::TlsTrust::from_der(&[der.to_vec()]).ok()?,
            extra_ca_der: Some(Arc::from(der)),
        })
    }

    /// Build a `HostTrust` from a list of OS root CA DER certificates plus an optional explicit CA DER.
    /// Individual malformed OS root certificates are skipped so a legacy OS store entry does not
    /// prevent valid system CAs from loading, while an explicit `extra_ca_der` must parse cleanly.
    pub(crate) fn from_der_list(os_ders: &[Vec<u8>], extra_ca_der: Option<&[u8]>) -> Option<Self> {
        use rustls::RootCertStore;
        use rustls::pki_types::CertificateDer;

        let mut probe = RootCertStore::empty();
        let mut valid: Vec<Vec<u8>> = Vec::with_capacity(os_ders.len() + usize::from(extra_ca_der.is_some()));
        if let Some(der) = extra_ca_der {
            if der.is_empty() || probe.add(CertificateDer::from(der.to_vec())).is_err() {
                return None;
            }
            valid.push(der.to_vec());
        }
        for der in os_ders {
            if !der.is_empty() && probe.add(CertificateDer::from(der.clone())).is_ok() {
                valid.push(der.clone());
            }
        }
        if valid.is_empty() {
            return None;
        }
        let refs: Vec<&[u8]> = valid.iter().map(Vec::as_slice).collect();
        Some(Self {
            tn5250: TlsTrust::from_der(&refs).ok()?,
            tn3270: tn3270::TlsTrust::from_der(&refs).ok()?,
            vt: vt::TlsTrust::from_der(&refs).ok()?,
            hostserver: hostserver::TlsTrust::from_der(&valid).ok()?,
            extra_ca_der: extra_ca_der.map(Arc::from),
        })
    }

    /// Load trusted root CA certificates from the host operating system's certificate store.
    pub(crate) fn load_os_root_ca_ders() -> Vec<Vec<u8>> {
        load_os_root_ca_ders_impl()
    }
}

#[cfg(windows)]
fn load_os_root_ca_ders_impl() -> Vec<Vec<u8>> {
    use std::ffi::c_void;

    #[repr(C)]
    struct CertContext {
        dw_cert_encoding_type: u32,
        pb_cert_encoded: *const u8,
        cb_cert_encoded: u32,
        p_cert_info: *const c_void,
        h_cert_store: *mut c_void,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CertOpenSystemStoreW(h_prov: usize, sz_subsystem_protocol: *const u16) -> *mut c_void;
        fn CertEnumCertificatesInStore(
            h_cert_store: *mut c_void,
            p_prev_cert_context: *const CertContext,
        ) -> *const CertContext;
        fn CertCloseStore(h_cert_store: *mut c_void, dw_flags: u32) -> i32;
    }

    let mut out = Vec::new();
    let store_name: Vec<u16> = "ROOT\0".encode_utf16().collect();
    unsafe {
        let store = CertOpenSystemStoreW(0, store_name.as_ptr());
        if store.is_null() {
            return out;
        }
        let mut ctx = CertEnumCertificatesInStore(store, std::ptr::null());
        while !ctx.is_null() {
            let entry = &*ctx;
            if !entry.pb_cert_encoded.is_null()
                && entry.cb_cert_encoded > 0
                && entry.cb_cert_encoded <= 65_536
            {
                let bytes = std::slice::from_raw_parts(
                    entry.pb_cert_encoded,
                    entry.cb_cert_encoded as usize,
                );
                out.push(bytes.to_vec());
            }
            ctx = CertEnumCertificatesInStore(store, ctx);
        }
        CertCloseStore(store, 0);
    }
    out
}

#[cfg(not(windows))]
fn load_os_root_ca_ders_impl() -> Vec<Vec<u8>> {
    fn decode_pem_base64(input: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(input.len() * 3 / 4);
        let mut buf: u32 = 0;
        let mut bits: u32 = 0;
        for b in input.bytes() {
            if b.is_ascii_whitespace() {
                continue;
            }
            if b == b'=' {
                break;
            }
            let val = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            buf = (buf << 6) | u32::from(val);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
                buf &= (1 << bits) - 1;
            }
        }
        Some(out)
    }

    let mut candidates: Vec<String> = Vec::new();
    if let Ok(env_file) = std::env::var("SSL_CERT_FILE") {
        let trimmed = env_file.trim();
        if !trimmed.is_empty() {
            candidates.push(trimmed.to_owned());
        }
    }
    for path in [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
        "/etc/ssl/ca-bundle.pem",
        "/etc/ssl/cert.pem",
    ] {
        candidates.push(path.to_owned());
    }

    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    for path in &candidates {
        let Ok(pem) = std::fs::read_to_string(path) else {
            continue;
        };
        let mut ders = Vec::new();
        let mut rest = pem.as_str();
        while let Some(start) = rest.find(BEGIN) {
            let after_begin = &rest[start + BEGIN.len()..];
            let Some(end) = after_begin.find(END) else {
                break;
            };
            if let Some(der) = decode_pem_base64(&after_begin[..end])
                && !der.is_empty()
            {
                ders.push(der);
            }
            rest = &after_begin[end + END.len()..];
        }
        if !ders.is_empty() {
            return ders;
        }
    }
    Vec::new()
}

#[derive(Clone)]
pub(crate) struct SettingsApi {
    pub(super) store: Arc<Mutex<SettingsStore>>,
    boot: u128,
    trust: Option<HostTrust>,
    operations: Arc<Semaphore>,
}

/// Computes TN5250E `IBMSUBSPW` substitute passwords on demand by querying the host's
/// `QPWDLVL` from the IBM i Sign-on Server (`8476` plaintext / `9476` TLS) via `ts5250-hostserver`.
struct HostServerSignonProvider {
    host: hostserver::Host,
    tls: Option<hostserver::TlsTrust>,
    credentials: HostCredentials,
}

impl AuthProvider for HostServerSignonProvider {
    fn respond(&mut self, server_seed: [u8; 8]) -> AuthFuture<'_> {
        Box::pin(async move {
            let config = match &self.tls {
                Some(trust) => hostserver::ClientConfig::tls(self.host.clone(), trust.clone()),
                None => Ok(hostserver::ClientConfig::plaintext(self.host.clone())),
            }
            .map_err(|_| AuthError::ProviderFailed)?;
            let client = hostserver::Client::prepare(config).map_err(|_| AuthError::ProviderFailed)?;
            let attrs = client.attributes().await.map_err(|_| AuthError::ProviderFailed)?;
            let raw_level = attrs.password_level().ok_or(AuthError::ProviderFailed)?;
            let level = PasswordLevel::try_from(raw_level).map_err(|_| AuthError::ProviderFailed)?;

            let mut client_seed_bytes = [0u8; 8];
            SystemRandom::new()
                .fill(&mut client_seed_bytes)
                .map_err(|_| AuthError::ProviderFailed)?;
            let substitute = password_substitute(
                &self.credentials,
                level,
                &HostSeed::new(client_seed_bytes),
                &HostSeed::new(server_seed),
            )
            .map_err(|_| AuthError::ProviderFailed)?;
            let kind = match level {
                PasswordLevel::Level0 | PasswordLevel::Level1 => SubstituteKind::Des,
                PasswordLevel::Level2 | PasswordLevel::Level3 => SubstituteKind::Sha1,
                PasswordLevel::Level4 => SubstituteKind::Sha512,
            };
            AuthResponse::new(kind, client_seed_bytes, substitute.expose().to_vec())
        })
    }
}

impl SettingsApi {
    pub(crate) fn new(
        store: Arc<Mutex<SettingsStore>>,
        trust: Option<HostTrust>,
    ) -> Result<Self, ApiError> {
        let mut boot = [0; 16];
        SystemRandom::new()
            .fill(&mut boot)
            .map_err(|_| ApiError::Unavailable)?;
        Ok(Self {
            store,
            boot: u128::from_be_bytes(boot),
            trust,
            operations: Arc::new(Semaphore::new(SETTINGS_OPERATIONS)),
        })
    }

    pub(super) fn host_trust_der(&self) -> Option<Arc<[u8]>> {
        self.trust
            .as_ref()
            .and_then(|trust| trust.extra_ca_der.clone())
    }

    pub(super) fn admit(&self, principal: Principal) -> Result<SettingsRequest, ApiError> {
        let slot = self
            .operations
            .clone()
            .try_acquire_owned()
            .map_err(|_| ApiError::Unavailable)?;
        Ok(SettingsRequest {
            principal,
            _slot: Arc::new(slot),
        })
    }

    fn version(
        &self,
        store: &SettingsStore,
        actor: &Actor,
        scope: &Scope,
    ) -> Result<String, ApiError> {
        let revision = store
            .configuration_revision(actor, scope)
            .map_err(super::Error::from)?;
        let scope = match scope {
            Scope::LocalPersonal => "local",
            Scope::Shared => "shared",
            Scope::Owned(id) => {
                return Ok(format!(
                    "{:032x}-owner-{}-{revision:x}",
                    self.boot,
                    id.as_str()
                ));
            }
        };
        Ok(format!("{:032x}-{scope}-{revision:x}", self.boot))
    }

    fn prepare(&self, endpoint: &Endpoint) -> Result<TransportConfig, Readiness> {
        let security = self
            .trust_for(endpoint)?
            .map_or(TransportSecurity::Plaintext, |trust| {
                TransportSecurity::Tls(trust.tn5250.clone())
            });
        TransportConfig::prepare(
            endpoint.host(),
            endpoint.port,
            security,
            ConnectTimeouts::default(),
        )
        .map_err(|_| Readiness::Unusable)
    }

    fn prepare_tn3270(&self, endpoint: &Endpoint) -> Result<tn3270::ConnectionConfig, Readiness> {
        let security = self
            .trust_for(endpoint)?
            .map_or(tn3270::Security::Plaintext, |trust| {
                tn3270::Security::Tls(trust.tn3270.clone())
            });
        tn3270::ConnectionConfig::prepare(endpoint.host(), endpoint.port, security)
            .map_err(|_| Readiness::Unusable)
    }

    fn prepare_vt(&self, endpoint: &Endpoint) -> Result<vt::ConnectionConfig, Readiness> {
        let security = self
            .trust_for(endpoint)?
            .map_or(vt::Security::Plaintext, |trust| {
                vt::Security::Tls(trust.vt.clone())
            });
        vt::ConnectionConfig::prepare(endpoint.host(), endpoint.port, security)
            .map_err(|_| Readiness::Unusable)
    }

    fn prepare_tn5250_authentication(
        &self,
        system: &System,
        selected: &SavedLookup<'_>,
    ) -> Option<Authentication> {
        if system.auto_signon != Some(true) || !matches!(selected.scope, Scope::Shared) {
            return None;
        }
        let user = system.signon_user.as_deref()?.trim();
        if user.is_empty() {
            return None;
        }
        let secret = selected
            .store
            .resolve_shared_credential(selected.actor, &system.id, |env_name| {
                std::env::var_os(env_name)
                    .and_then(|value| PlainSecret::new(value.into_encoded_bytes()).ok())
            })
            .ok()??;
        let pw_utf8 = std::str::from_utf8(secret.as_bytes()).ok()?;
        let pw_trimmed = pw_utf8.trim_end_matches(' ');
        if pw_trimmed.is_empty() {
            return None;
        }
        let user_id = HostUserId::new(user).ok()?;
        let password = HostPassword::new(pw_trimmed.to_owned()).ok()?;
        let host = hostserver::Host::new(system.endpoint.host()).ok()?;
        let tls = self
            .trust_for(&system.endpoint)
            .ok()?
            .map(|trust| trust.hostserver.clone());
        let user_utf16: Vec<u16> = user.to_ascii_uppercase().encode_utf16().collect();
        Some(Authentication::new_dynamic(
            user_utf16,
            HostServerSignonProvider {
                host,
                tls,
                credentials: HostCredentials::new(user_id, password),
            },
        ))
    }

    fn prepare_display(
        &self,
        endpoint: &Endpoint,
        spec: Option<DisplaySpec>,
        selected: &SavedLookup<'_>,
        system: Option<&System>,
    ) -> Result<TerminalPlan, Readiness> {
        match spec {
            Some(DisplaySpec::Tn5250 {
                ccsid,
                device_name,
                associated_printer,
                enhanced,
                screen_size,
                katakana_variant,
            }) => {
                let transport = self.prepare(endpoint)?;
                let alternate = match screen_size.as_deref() {
                    Some("24x80") => ScreenSize::Size24x80,
                    _ => ScreenSize::Size27x132,
                };
                let mut options = DisplayOptions::new(DisplayConfig { ccsid, alternate });
                if enhanced {
                    options.profile = ts5250_tn5250::datastream::query_reply::DisplayProfile::Enhanced;
                }
                if let Some((kbd_type, code_page, char_set)) =
                    tn5250_device_env(ccsid, katakana_variant.as_deref())
                {
                    options.keyboard = Some(kbd_type.encode_utf16().collect());
                    options.code_page = Some(code_page);
                    options.character_set = Some(char_set);
                }
                options.device_name = device_name;
                if let Some(sys) = system {
                    options.authentication = self.prepare_tn5250_authentication(sys, selected);
                }
                let associated = match associated_printer {
                    Some(SavedAssociation::Device { name }) => {
                        options.associated_printer = Some(name.as_str().encode_utf16().collect());
                        None
                    }
                    Some(SavedAssociation::Session { session }) => {
                        let (printer, system) = selected
                            .store
                            .resolve_session(selected.actor, selected.scope, &session)
                            .map_err(|_| Readiness::Unusable)?;
                        Some(self.prepare_saved_printer(printer, system, selected)?)
                    }
                    None => None,
                };
                Ok(TerminalPlan {
                    connect: ConnectPlan::Tn5250(Box::new((
                        transport, options, associated,
                    ))),
                    katakana_variant,
                })
            }
            Some(DisplaySpec::Tn3270(options)) => Ok(TerminalPlan {
                connect: ConnectPlan::Tn3270(self.prepare_tn3270(endpoint)?, options),
                katakana_variant: None,
            }),
            Some(DisplaySpec::Vt(options)) => Ok(TerminalPlan {
                connect: ConnectPlan::Vt(self.prepare_vt(endpoint)?, options),
                katakana_variant: None,
            }),
            None => Err(Readiness::WrongKind),
        }
    }

    fn prepare_printer(
        &self,
        endpoint: &Endpoint,
        spec: Option<(PrinterOptions, PrinterOutputPolicy)>,
    ) -> Result<printer::Plan, Readiness> {
        let (options, policy) = spec.ok_or(Readiness::WrongKind)?;
        Ok((self.prepare(endpoint)?, options, policy))
    }

    fn prepare_saved_printer(
        &self,
        session: &Session,
        system: &System,
        selected: &SavedLookup<'_>,
    ) -> Result<printer::Prepared, Readiness> {
        let spec = session
            .printer_spec(system)
            .map_err(|_| Readiness::Unusable)?;
        let plan = self.prepare_printer(&system.endpoint, spec)?;
        let revision = selected
            .store
            .configuration_revision(selected.actor, selected.scope)
            .map_err(|_| Readiness::Unusable)?;
        let (auto_pdf_directory, auto_print_printer) = if matches!(selected.scope, Scope::Shared) {
            let policy = selected
                .store
                .shared_printer_policy(selected.actor, &session.id)
                .map_err(|_| Readiness::Unusable)?;
            let dir = policy.and_then(|p| p.auto_pdf_directory.clone());
            let printer = policy.and_then(|p| {
                if p.auto_print {
                    p.auto_print_printer.clone()
                } else {
                    None
                }
            });
            (dir, printer)
        } else {
            (None, None)
        };
        let pdf_options = session
            .printer_options
            .as_ref()
            .map(|opts| printer::pdf::PdfOptions {
                page_size: opts.page_size.clone(),
                font_size: opts.font_size,
            })
            .unwrap_or_default();
        Ok(printer::Prepared {
            label: session.label.clone(),
            target: printer::Target {
                scope: selected.scope.clone(),
                revision,
                session: session.id.clone(),
            },
            plan,
            auto_pdf_directory,
            auto_print_printer,
            pdf_options,
        })
    }

    fn trust_for(&self, endpoint: &Endpoint) -> Result<Option<&HostTrust>, Readiness> {
        match endpoint.security {
            Security::Plaintext => Ok(None),
            Security::Tls => self
                .trust
                .as_ref()
                .map(Some)
                .ok_or(Readiness::TrustRequired),
        }
    }

    fn replace(
        &self,
        store: &mut SettingsStore,
        actor: &Actor,
        scope: &Scope,
        input: Replacement,
    ) -> Result<Response, ApiError> {
        if input.version != self.version(store, actor, scope)? {
            return Err(ApiError::Conflict);
        }
        let storage = store
            .replace_configuration(actor, scope, input.configuration)
            .map_err(super::Error::from)?;
        let version = self.version(store, actor, scope)?;
        Ok(json(
            StatusCode::OK,
            serde_json::json!({"storage":commit_label(storage), "version":version}),
        ))
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/settings", get(configuration).put(replace))
        .route("/settings/appearance", get(appearance).put(set_appearance))
        .route("/settings/sessions/{id}", get(session))
        .route(
            "/settings/credentials/{id}",
            get(credential)
                .put(set_credential)
                .delete(remove_credential),
        )
        .route(
            "/settings/printer-policy/{id}",
            get(printer).put(set_printer).delete(remove_printer),
        )
        .route(
            "/settings/webhook-secret/{id}",
            put(set_webhook_secret).delete(remove_webhook_secret),
        )
        .route_layer(middleware::from_fn_with_state(api.clone(), limit))
        .with_state(api)
}

#[derive(Clone)]
pub(super) struct SettingsRequest {
    pub(super) principal: Principal,
    pub(super) _slot: Arc<OwnedSemaphorePermit>,
}

pub(super) async fn limit(
    State(api): State<Api>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    // Apply backpressure before a body is read or a job can block on the store.
    let principal = request
        .extensions()
        .get::<Access>()
        .cloned()
        .ok_or(ApiError::Unauthorized)?
        .require()?;
    let owner = api.settings.as_ref().ok_or(ApiError::Missing)?;
    request.extensions_mut().insert(owner.admit(principal)?);
    Ok(next.run(request).await)
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    scope: Option<Lane>,
    owner: Option<Identifier>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Lane {
    Personal,
    Shared,
}

impl Selection {
    fn scope(self, actor: &Actor) -> Result<Scope, ApiError> {
        match (self.scope.unwrap_or(Lane::Personal), self.owner, actor) {
            (Lane::Shared, None, _) => Ok(Scope::Shared),
            (Lane::Shared, Some(_), _) => Err(ApiError::BadRequest),
            (Lane::Personal, Some(owner), _) => Ok(Scope::Owned(owner)),
            (Lane::Personal, None, Actor::Local) => Ok(Scope::LocalPersonal),
            (Lane::Personal, None, Actor::Administrator(id) | Actor::User(id)) => {
                Ok(Scope::Owned(id.clone()))
            }
        }
    }
}

pub(super) enum HostSecurity {
    Plaintext,
    Tls(hostserver::TlsTrust),
}

pub(super) struct HostTarget {
    pub(super) host: hostserver::Host,
    pub(super) security: HostSecurity,
    pub(super) stored_password: Option<PlainSecret>,
    pub(super) ccsid: Option<u32>,
    pub(super) spool_ccsid: Option<u32>,
}

/// Resolve an authorized saved system for `/api/host/*` without exposing `Endpoint.port` or leaking secrets.
pub(super) async fn resolve_host_target(
    api: &Api,
    principal: &Principal,
    selection: Selection,
    system_id: Identifier,
    use_stored_credential: bool,
) -> Result<HostTarget, ApiError> {
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let access = owner.admit(principal.clone())?;
    let authority = api.authority.clone();
    tokio::task::spawn_blocking(move || {
        let SettingsRequest { principal, _slot } = access;
        let store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
        let actor = authority.actor(&principal)?;
        let scope = selection.scope(&actor)?;
        if use_stored_credential && !matches!(scope, Scope::Shared) {
            return Err(ApiError::BadRequest);
        }
        let configuration = store
            .configuration(&actor, &scope)
            .map_err(super::Error::from)?
            .ok_or(ApiError::Missing)?;
        let system = configuration
            .systems
            .iter()
            .find(|item| item.id == system_id)
            .ok_or(ApiError::Missing)?;
        let host =
            hostserver::Host::new(system.endpoint.host()).map_err(|_| ApiError::BadRequest)?;
        let security = match owner.trust_for(&system.endpoint) {
            Ok(None) => HostSecurity::Plaintext,
            Ok(Some(trust)) => HostSecurity::Tls(trust.hostserver.clone()),
            Err(readiness) => return Err(readiness_error(readiness)),
        };
        let stored_password = if use_stored_credential {
            let resolved = store
                .resolve_shared_credential(&actor, &system_id, |env_name| {
                    std::env::var_os(env_name)
                        .and_then(|value| PlainSecret::new(value.into_encoded_bytes()).ok())
                })
                .map_err(super::Error::from)?;
            Some(resolved.ok_or(ApiError::Conflict)?)
        } else {
            None
        };
        Ok(HostTarget {
            host,
            security,
            stored_password,
            ccsid: system.ccsid,
            spool_ccsid: system.spool_ccsid,
        })
    })
    .await
    .map_err(|_| ApiError::Unavailable)?
}

/// Decrypt a stored shared webhook secret in memory for an authorized watch runtime.
pub(super) async fn resolve_webhook_secret(
    api: &Api,
    principal: &Principal,
    session_id: Identifier,
) -> Result<Option<PlainSecret>, ApiError> {
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let access = owner.admit(principal.clone())?;
    let authority = api.authority.clone();
    tokio::task::spawn_blocking(move || {
        let SettingsRequest { principal, _slot } = access;
        let store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
        let actor = authority.actor(&principal)?;
        store
            .resolve_shared_webhook_secret(&actor, &session_id)
            .map_err(super::Error::from)
            .map_err(ApiError::from)
    })
    .await
    .map_err(|_| ApiError::Unavailable)?
}

pub(super) async fn resolve_display(
    api: &Api,
    principal: &Principal,
    selection: Selection,
    id: Identifier,
) -> Result<(Label, TerminalPlan), ApiError> {
    resolve_saved(
        api,
        principal,
        selection,
        id,
        |owner, session, system, selected| {
            let spec = session.display_spec(system).map_err(super::Error::from)?;
            owner
                .prepare_display(&system.endpoint, spec, selected, Some(system))
                .map_err(readiness_error)
        },
    )
    .await
}

pub(super) async fn resolve_printer(
    api: &Api,
    principal: &Principal,
    selection: Selection,
    id: Identifier,
) -> Result<printer::Prepared, ApiError> {
    let (_, prepared) = resolve_saved(
        api,
        principal,
        selection,
        id,
        |owner, session, system, selected| {
            owner
                .prepare_saved_printer(session, system, selected)
                .map_err(readiness_error)
        },
    )
    .await?;
    Ok(prepared)
}

fn readiness_error(readiness: Readiness) -> ApiError {
    match readiness {
        Readiness::TrustRequired | Readiness::WrongKind => ApiError::Conflict,
        _ => ApiError::BadRequest,
    }
}

struct SavedLookup<'a> {
    store: &'a SettingsStore,
    actor: &'a Actor,
    scope: &'a Scope,
}

async fn resolve_saved<T: Send + 'static>(
    api: &Api,
    principal: &Principal,
    selection: Selection,
    id: Identifier,
    prepare: impl FnOnce(&SettingsApi, &Session, &System, &SavedLookup<'_>) -> Result<T, ApiError>
    + Send
    + 'static,
) -> Result<(Label, T), ApiError> {
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let access = owner.admit(principal.clone())?;
    let authority = api.authority.clone();
    tokio::task::spawn_blocking(move || {
        let SettingsRequest { principal, _slot } = access;
        let store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
        let actor = authority.actor(&principal)?;
        let scope = selection.scope(&actor)?;
        let (session, system) = store
            .resolve_session(&actor, &scope, &id)
            .map_err(super::Error::from)?;
        let selected = SavedLookup {
            store: &store,
            actor: &actor,
            scope: &scope,
        };
        let plan = prepare(&owner, session, system, &selected)?;
        Ok((session.label.clone(), plan))
    })
    .await
    .map_err(|_| ApiError::Unavailable)?
}

type Selector = Result<Query<Selection>, QueryRejection>;
type Resource = Result<Path<Identifier>, PathRejection>;

fn selection(selector: Selector) -> Result<Selection, ApiError> {
    selector
        .map(|Query(selection)| selection)
        .map_err(|_| ApiError::BadRequest)
}

fn resource(path: Resource) -> Result<Identifier, ApiError> {
    path.map(|Path(id)| id).map_err(|_| ApiError::BadRequest)
}

#[derive(Serialize)]
struct Snapshot {
    version: String,
    configuration: Configuration,
}

pub(super) async fn configuration_snapshot(
    api: &Api,
    principal: &Principal,
    chosen: Selection,
) -> Result<Response, ApiError> {
    let owner = api.settings.as_ref().ok_or(ApiError::Missing)?;
    let access = owner.admit(principal.clone())?;
    read(api, access, move |owner, store, actor| {
        let scope = chosen.scope(actor)?;
        let version = owner.version(store, actor, &scope)?;
        let current = store
            .projected_configuration(actor, &scope)
            .map_err(super::Error::from)?;
        Ok(json(
            StatusCode::OK,
            Snapshot {
                version,
                configuration: current,
            },
        ))
    })
    .await
}

async fn configuration(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    selector: Selector,
) -> Result<Response, ApiError> {
    let chosen = selection(selector)?;
    read(&api, access, move |owner, store, actor| {
        let scope = chosen.scope(actor)?;
        let version = owner.version(store, actor, &scope)?;
        let current = store
            .projected_configuration(actor, &scope)
            .map_err(super::Error::from)?;
        Ok(json(
            StatusCode::OK,
            Snapshot {
                version,
                configuration: current,
            },
        ))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replacement {
    version: String,
    #[serde(deserialize_with = "crate::settings::deserialize_object")]
    configuration: Configuration,
}

fn scope_label(scope: &Scope) -> String {
    match scope {
        Scope::Shared => "shared".to_owned(),
        Scope::LocalPersonal => "local".to_owned(),
        Scope::Owned(id) => format!("user:{}", id.as_str()),
    }
}

async fn replace(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    selector: Selector,
    request: Request,
) -> Result<Response, ApiError> {
    let chosen = selection(selector)?;
    let input: Replacement = decode_with_limit(request, MAX_CONFIG_BODY).await?;
    let audit = api.audit.clone();
    write(api, access, move |owner, store, actor| {
        let scope = chosen.scope(actor)?;
        let target = Some(scope_label(&scope));
        let res = owner.replace(store, actor, &scope, input);
        audit.record(
            actor,
            "settings.configuration.replace",
            target,
            if res.is_ok() { "ok" } else { "error" },
        );
        res
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Readiness {
    Ready,
    TrustRequired,
    Unusable,
    WrongKind,
}

async fn session(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    selector: Selector,
    path: Resource,
) -> Result<Response, ApiError> {
    let chosen = selection(selector)?;
    let id = resource(path)?;
    read(&api, access, move |owner, store, actor| {
        let scope = chosen.scope(actor)?;
        let (session, system) = store
            .resolve_session(actor, &scope, &id)
            .map_err(super::Error::from)?;
        let readiness = match session.kind {
            SessionKind::Printer => {
                let spec = session.printer_spec(system).map_err(super::Error::from)?;
                owner.prepare_printer(&system.endpoint, spec).map(|_| ())
            }
            SessionKind::DtaqWatch | SessionKind::MsgWatch => {
                owner.trust_for(&system.endpoint).map(|_| ())
            }
            SessionKind::Display | SessionKind::Tn3270 | SessionKind::Vt => {
                let spec = session.display_spec(system).map_err(super::Error::from)?;
                let selected = SavedLookup {
                    store,
                    actor,
                    scope: &scope,
                };
                owner
                    .prepare_display(&system.endpoint, spec, &selected, None)
                    .map(|_| ())
            }
        }
        .err()
        .unwrap_or(Readiness::Ready);
        let mut projected = session.clone();
        if let Some(webhook) = &mut projected.webhook {
            webhook.has_secret = matches!(scope, Scope::Shared)
                && store
                    .has_shared_webhook_secret(actor, &projected.id)
                    .unwrap_or(false);
        }
        Ok(json(
            StatusCode::OK,
            serde_json::json!({ "session": projected, "readiness": readiness }),
        ))
    })
    .await
}

#[derive(Serialize)]
struct Presence {
    present: bool,
}

async fn credential(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    uri: Uri,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, &uri)?;
    let id = resource(path)?;
    read(&api, permitted, move |_, store, actor| {
        let present = store
            .has_shared_credential(actor, &id)
            .map_err(super::Error::from)?;
        Ok(json(StatusCode::OK, Presence { present }))
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum NewCredential {
    Password { password: String },
    Environment { provider: String },
}

async fn set_credential(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    request: Request,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, request.uri())?;
    let id = resource(path)?;
    let input = match decode(request).await? {
        NewCredential::Password { password } => CredentialChange::Store(
            PlainSecret::new(password.into_bytes()).map_err(super::Error::from)?,
        ),
        NewCredential::Environment { provider } => CredentialChange::Environment(provider),
    };
    apply_credential(api, permitted, id, input).await
}

async fn remove_credential(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    uri: Uri,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, &uri)?;
    apply_credential(api, permitted, resource(path)?, CredentialChange::Remove).await
}

enum CredentialChange {
    Store(PlainSecret),
    Environment(String),
    Remove,
}

async fn apply_credential(
    api: Api,
    access: SettingsRequest,
    id: Identifier,
    change: CredentialChange,
) -> Result<Response, ApiError> {
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let action = match &change {
            CredentialChange::Remove => "settings.credential.remove",
            CredentialChange::Store(_) | CredentialChange::Environment(_) => {
                "settings.credential.set"
            }
        };
        let input = match &change {
            CredentialChange::Store(secret) => CredentialInput::Store(secret),
            CredentialChange::Environment(provider) => CredentialInput::Environment(provider),
            CredentialChange::Remove => CredentialInput::Remove,
        };
        let res = store
            .set_shared_credential(actor, &id, input)
            .map_err(super::Error::from)
            .map_err(ApiError::from);
        audit.record(
            actor,
            action,
            Some(id.as_str().to_owned()),
            if res.is_ok() { "ok" } else { "error" },
        );
        let storage = res?;
        let present = !matches!(change, CredentialChange::Remove);
        Ok(json(
            StatusCode::OK,
            serde_json::json!({"storage":commit_label(storage), "present":present}),
        ))
    })
    .await
}

async fn printer(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    uri: Uri,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, &uri)?;
    let id = resource(path)?;
    read(&api, permitted, move |_, store, actor| {
        let policy = store
            .shared_printer_policy(actor, &id)
            .map_err(super::Error::from)?;
        Ok(json(StatusCode::OK, serde_json::json!({ "policy":policy })))
    })
    .await
}

async fn set_printer(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    request: Request,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, request.uri())?;
    let id = resource(path)?;
    let policy: PrinterPolicy = decode(request).await?;
    apply_printer(api, permitted, id, Some(policy)).await
}

async fn remove_printer(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    uri: Uri,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, &uri)?;
    apply_printer(api, permitted, resource(path)?, None).await
}

async fn apply_printer(
    api: Api,
    access: SettingsRequest,
    id: Identifier,
    policy: Option<PrinterPolicy>,
) -> Result<Response, ApiError> {
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let action = if policy.is_some() {
            "settings.printer_policy.set"
        } else {
            "settings.printer_policy.remove"
        };
        let res = store
            .set_shared_printer_policy(actor, &id, policy)
            .map_err(super::Error::from)
            .map_err(ApiError::from);
        audit.record(
            actor,
            action,
            Some(id.as_str().to_owned()),
            if res.is_ok() { "ok" } else { "error" },
        );
        let storage = res?;
        Ok(json(
            StatusCode::OK,
            serde_json::json!({"storage":commit_label(storage)}),
        ))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewWebhookSecret {
    secret: String,
}

async fn set_webhook_secret(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    request: Request,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, request.uri())?;
    let id = resource(path)?;
    let input: NewWebhookSecret = decode(request).await?;
    if input.secret.is_empty() {
        return Err(ApiError::BadRequest);
    }
    let secret = PlainSecret::new(input.secret.into_bytes()).map_err(super::Error::from)?;
    apply_webhook_secret(api, permitted, id, Some(secret)).await
}

async fn remove_webhook_secret(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    path: Resource,
    uri: Uri,
) -> Result<Response, ApiError> {
    let permitted = shared_authority(&api, access, &uri)?;
    apply_webhook_secret(api, permitted, resource(path)?, None).await
}

async fn apply_webhook_secret(
    api: Api,
    access: SettingsRequest,
    id: Identifier,
    secret: Option<PlainSecret>,
) -> Result<Response, ApiError> {
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let action = if secret.is_some() {
            "settings.webhook_secret.set"
        } else {
            "settings.webhook_secret.remove"
        };
        let res = store
            .set_shared_webhook_secret(actor, &id, secret.as_ref())
            .map_err(super::Error::from)
            .map_err(ApiError::from);
        audit.record(
            actor,
            action,
            Some(id.as_str().to_owned()),
            if res.is_ok() { "ok" } else { "error" },
        );
        let storage = res?;
        let has_secret = secret.is_some();
        Ok(json(
            StatusCode::OK,
            serde_json::json!({"storage":commit_label(storage), "has_secret":has_secret}),
        ))
    })
    .await
}

fn shared_authority(
    api: &Api,
    access: SettingsRequest,
    uri: &Uri,
) -> Result<SettingsRequest, ApiError> {
    if !matches!(
        api.authority.actor(&access.principal)?,
        Actor::Local | Actor::Administrator(_)
    ) {
        return Err(ApiError::Forbidden);
    }
    if uri.query().is_some() {
        return Err(ApiError::BadRequest);
    }
    Ok(access)
}

pub(super) fn personal_scope(actor: &Actor) -> Scope {
    match actor {
        Actor::Local => Scope::LocalPersonal,
        Actor::Administrator(id) | Actor::User(id) => Scope::Owned(id.clone()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppearanceUpdate {
    theme: Theme,
    #[serde(default)]
    font_points: Option<u8>,
}

async fn appearance(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
) -> Result<Response, ApiError> {
    read(&api, access, |_, store, actor| {
        let scope = personal_scope(actor);
        let value = store
            .appearance(actor, &scope)
            .map_err(super::Error::from)?;
        Ok(json(StatusCode::OK, value))
    })
    .await
}

async fn set_appearance(
    State(api): State<Api>,
    Extension(access): Extension<SettingsRequest>,
    request: Request,
) -> Result<Response, ApiError> {
    let update: AppearanceUpdate = decode_with_limit(request, 1024).await?;
    let audit = api.audit.clone();
    write(api, access, move |_, store, actor| {
        let scope = personal_scope(actor);
        let current = store
            .appearance(actor, &scope)
            .map_err(super::Error::from)?;
        let points = update.font_points.unwrap_or_else(|| current.font_points());
        let next = Appearance::new(update.theme, points).map_err(super::Error::from)?;
        let res = store
            .set_appearance(actor, &scope, next)
            .map_err(super::Error::from)
            .map_err(ApiError::from);
        audit.record(
            actor,
            "settings.appearance.update",
            None,
            if res.is_ok() { "ok" } else { "error" },
        );
        let _ = res?;
        Ok(json(StatusCode::OK, next))
    })
    .await
}

pub(super) async fn read(
    api: &Api,
    access: SettingsRequest,
    operation: impl FnOnce(&SettingsApi, &SettingsStore, &Actor) -> Result<Response, ApiError>
    + Send
    + 'static,
) -> Result<Response, ApiError> {
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let authority = api.authority.clone();
    let principal = access.principal.clone();
    let reply = tokio::task::spawn_blocking(move || {
        let SettingsRequest {
            principal: caller,
            _slot,
        } = access;
        let store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
        let actor = authority.actor(&caller)?;
        operation(&owner, &store, &actor)
    })
    .await
    .map_err(|_| ApiError::Unavailable)?;
    Ok(api.publish(
        &principal,
        reply.unwrap_or_else(IntoResponse::into_response),
    ))
}

pub(super) async fn write(
    api: Api,
    access: SettingsRequest,
    operation: impl FnOnce(&SettingsApi, &mut SettingsStore, &Actor) -> Result<Response, ApiError>
    + Send
    + 'static,
) -> Result<Response, ApiError> {
    let owner = api.settings.clone().ok_or(ApiError::Missing)?;
    let (send, received) = oneshot::channel();
    tokio::spawn(async move {
        let authority = api.authority.clone();
        let principal = access.principal.clone();
        let reply = match api.writes.admit() {
            Ok(lease) => tokio::task::spawn_blocking(move || {
                let _lease = lease;
                let SettingsRequest {
                    principal: caller,
                    _slot,
                } = access;
                let mut store = owner.store.lock().map_err(|_| ApiError::Unavailable)?;
                let actor = authority.actor(&caller)?;
                let _permit = authority.admit(&caller, None)?;
                operation(&owner, &mut store, &actor)
            })
            .await
            .unwrap_or(Err(ApiError::Unavailable)),
            Err(error) => Err(error),
        };
        let reply = reply.unwrap_or_else(IntoResponse::into_response);
        let _ = api.authority.publish(&principal, None, reply, send);
    });
    received.await.map_err(|_| ApiError::Unauthorized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authority::Authority,
        settings::{Authentication, WriteFault, initialize_accounts},
    };
    use std::time::Duration;
    use zeroize::Zeroizing;

    fn path() -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        (root, state)
    }

    fn fixture() -> Configuration {
        serde_json::from_value(serde_json::json!({
            "systems":[{"id":"fixture","label":"端末","endpoint":{"host":"127.0.0.1","port":23,"security":"plaintext"}}],
            "sessions":[]
        })).unwrap()
    }

    #[test]
    fn settings_compare_and_swap_keeps_version_on_failed_replacement() {
        let (_root, path) = path();
        let store = SettingsStore::open(&path, Authentication::Local, None).unwrap();
        let owner = SettingsApi::new(Arc::new(Mutex::new(store)), None).unwrap();
        let mut store = owner.store.lock().unwrap();
        let actor = Actor::Local;
        let scope = Scope::Shared;
        let version = owner.version(&store, &actor, &scope).unwrap();
        let input = || Replacement {
            version: version.clone(),
            configuration: fixture(),
        };
        store.write_fault(Some(WriteFault::Replace));
        assert!(matches!(
            owner.replace(&mut store, &actor, &scope, input()),
            Err(ApiError::Unavailable)
        ));
        assert_eq!(owner.version(&store, &actor, &scope).unwrap(), version);
        assert!(
            store
                .configuration(&actor, &scope)
                .unwrap()
                .unwrap()
                .systems
                .is_empty()
        );
        assert!(!path.join("server-settings.json").exists());
        store.write_fault(Some(WriteFault::DirectorySync));
        let receipt = owner.replace(&mut store, &actor, &scope, input()).unwrap();
        assert_eq!(receipt.status(), StatusCode::OK);
        assert_ne!(owner.version(&store, &actor, &scope).unwrap(), version);
        assert_eq!(
            store
                .configuration(&actor, &scope)
                .unwrap()
                .unwrap()
                .systems
                .len(),
            1
        );
        assert!(matches!(
            owner.replace(&mut store, &actor, &scope, input()),
            Err(ApiError::Conflict)
        ));
    }

    #[test]
    fn settings_slots_reject_saturation_until_the_owned_clone_settles() {
        let (_root, state) = path();
        let store = SettingsStore::open(&state, Authentication::Local, None).unwrap();
        let owner = SettingsApi::new(Arc::new(Mutex::new(store)), None).unwrap();
        let auth = Authority::local().unwrap();
        let principal = auth.local_principal().unwrap();
        let mut leases: Vec<_> = (0..SETTINGS_OPERATIONS)
            .map(|_| owner.admit(principal.clone()).unwrap())
            .collect();
        assert!(matches!(
            owner.admit(principal.clone()),
            Err(ApiError::Unavailable)
        ));
        let blocked_request = leases.pop().unwrap();
        let worker = blocked_request.clone();
        drop(blocked_request);
        assert!(matches!(
            owner.admit(principal.clone()),
            Err(ApiError::Unavailable)
        ));
        drop(worker);
        assert!(owner.admit(principal).is_ok());
    }

    #[test]
    fn settings_write_waiting_for_store_loses_admission_when_cookie_is_revoked() {
        let (_root, path) = path();
        let user = Identifier::new("fixture-admin").unwrap();
        let password = b"synthetic-waiting-write";
        initialize_accounts(&path, user.clone(), password.as_slice()).unwrap();
        let store = SettingsStore::open(&path, Authentication::Authenticated, None).unwrap();
        let auth = Authority::authenticated(store).unwrap();
        let owner = SettingsApi::new(auth.settings().unwrap(), None).unwrap();
        let api = Api::new(
            "127.0.0.1:49000".parse().unwrap(),
            auth.clone(),
            Default::default(),
            Some(owner.clone()),
        );
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let principal = auth
                    .login(user, Zeroizing::new(password.to_vec()))
                    .await
                    .result
                    .unwrap()
                    .principal;
                let (locked, held) = oneshot::channel();
                let (unlock, release) = std::sync::mpsc::channel();
                let thread = std::thread::spawn(move || {
                    let _lock = owner.store.lock().unwrap();
                    locked.send(()).unwrap();
                    release.recv().unwrap();
                });
                held.await.unwrap();
                let task = tokio::spawn(write(
                    api.clone(),
                    api.settings
                        .as_ref()
                        .unwrap()
                        .admit(principal.clone())
                        .unwrap(),
                    |_, store, actor| {
                        store
                            .replace_configuration(actor, &Scope::Shared, fixture())
                            .map_err(super::super::Error::from)?;
                        Ok(StatusCode::OK.into_response())
                    },
                ));
                tokio::time::timeout(Duration::from_secs(2), async {
                    while api.writes.active() == 0 {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
                let logout = auth.begin_logout(&principal).unwrap();
                unlock.send(()).unwrap();
                thread.join().unwrap();
                assert!(matches!(task.await.unwrap(), Err(ApiError::Unauthorized)));
                assert!(!path.join("server-settings.json").exists());
                logout.commit().unwrap();
            });
    }

    #[test]
    fn prepare_display_populates_tn5250_device_env_and_rejects_watch_sessions() {
        let (_root, state) = path();
        let store = SettingsStore::open(&state, Authentication::Local, None).unwrap();
        let owner = SettingsApi::new(Arc::new(Mutex::new(store)), None).unwrap();
        let store = owner.store.lock().unwrap();
        let selected = SavedLookup {
            store: &store,
            actor: &Actor::Local,
            scope: &Scope::LocalPersonal,
        };
        let endpoint = Endpoint::new("127.0.0.1", 23, Security::Plaintext).unwrap();

        let cases = [
            (37, None, Some(("USB", 37, 697))),
            (930, None, Some(("JKB", 290, 1172))),
            (930, Some("katakana"), Some(("JKB", 290, 332))),
            (930, Some("katakana-ex"), Some(("JKB", 290, 1172))),
            (5026, Some("katakana"), Some(("JKB", 290, 1172))),
            (1399, None, Some(("JPE", 1027, 32000))),
            (65535, None, None),
        ];
        for (ccsid, variant, expected) in cases {
            let spec = DisplaySpec::Tn5250 {
                ccsid,
                device_name: None,
                associated_printer: None,
                enhanced: false,
                screen_size: None,
                katakana_variant: variant.map(str::to_owned),
            };
            let plan = owner
                .prepare_display(&endpoint, Some(spec), &selected, None)
                .unwrap();
            let ConnectPlan::Tn5250(boxed) = plan.connect else {
                panic!("expected TN5250 connect plan");
            };
            let (_, options, _) = *boxed;
            match expected {
                Some((kbd, cp, cs)) => {
                    assert_eq!(
                        options.keyboard,
                        Some(kbd.encode_utf16().collect::<Vec<_>>()),
                        "ccsid={ccsid} variant={variant:?}"
                    );
                    assert_eq!(options.code_page, Some(cp));
                    assert_eq!(options.character_set, Some(cs));
                }
                None => {
                    assert_eq!(options.keyboard, None);
                    assert_eq!(options.code_page, None);
                    assert_eq!(options.character_set, None);
                }
            }
        }

        // Watch sessions produce None from display_spec / printer_spec and are rejected with WrongKind.
        assert!(matches!(
            owner.prepare_display(&endpoint, None, &selected, None),
            Err(Readiness::WrongKind)
        ));
        assert!(matches!(
            owner.prepare_printer(&endpoint, None),
            Err(Readiness::WrongKind)
        ));
    }

    #[test]
    fn settings_mutations_record_audit_entries_without_secrets() {
        use crate::settings::{SavedWebhook, SecretKey};

        let (_root, state) = path();
        let key = SecretKey::from_bytes([7; 32]);
        let store = SettingsStore::open(&state, Authentication::Local, Some(key)).unwrap();
        let owner = SettingsApi::new(Arc::new(Mutex::new(store)), None).unwrap();
        let auth = Authority::local().unwrap();
        let principal = auth.local_principal().unwrap();
        let api = Api::new(
            "127.0.0.1:49001".parse().unwrap(),
            auth,
            Default::default(),
            Some(owner),
        );

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut config = fixture();
            config.sessions.push(Session {
                id: Identifier::new("hook1").unwrap(),
                label: Label::new("Watch").unwrap(),
                system: Identifier::new("fixture").unwrap(),
                kind: SessionKind::DtaqWatch,
                ccsid: None,
                device: None,
                display_options: None,
                printer_options: None,
                keep_alive: None,
                keep_alive_options: None,
                idle_timeout: None,
                connection_hold: None,
                watermark: None,
                rescue_action: None,
                auto_start: None,
                device_name_retry: None,
                pc_command: None,
                associated_printer_timeout: None,
                close_associated_printer_with_last_session: None,
                dtaq_watch: None,
                msg_watch: None,
                webhook: Some(SavedWebhook {
                    url: "https://example.test/hook".to_owned(),
                    secret_header: None,
                    secret_env: None,
                    timeout_sec: None,
                    max_attempts: None,
                    has_secret: false,
                }),
            });
            config.sessions.push(Session {
                id: Identifier::new("prt1").unwrap(),
                label: Label::new("Printer").unwrap(),
                system: Identifier::new("fixture").unwrap(),
                kind: SessionKind::Printer,
                ccsid: None,
                device: None,
                display_options: None,
                printer_options: None,
                keep_alive: None,
                keep_alive_options: None,
                idle_timeout: None,
                connection_hold: None,
                watermark: None,
                rescue_action: None,
                auto_start: None,
                device_name_retry: None,
                pc_command: None,
                associated_printer_timeout: None,
                close_associated_printer_with_last_session: None,
                dtaq_watch: None,
                msg_watch: None,
                webhook: None,
            });
            {
                let mut store = api.settings.as_ref().unwrap().store.lock().unwrap();
                store
                    .replace_configuration(&Actor::Local, &Scope::Shared, config)
                    .unwrap();
            }

            let admit = || api.settings.as_ref().unwrap().admit(principal.clone()).unwrap();

            let resp = apply_credential(
                api.clone(),
                admit(),
                Identifier::new("fixture").unwrap(),
                CredentialChange::Store(PlainSecret::new(b"top-secret-pw".to_vec()).unwrap()),
            )
            .await
            .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);

            let resp = apply_webhook_secret(
                api.clone(),
                admit(),
                Identifier::new("hook1").unwrap(),
                Some(PlainSecret::new(b"top-secret-hook".to_vec()).unwrap()),
            )
            .await
            .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);

            let resolved = resolve_webhook_secret(
                &api,
                &principal,
                Identifier::new("hook1").unwrap(),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(resolved.as_bytes(), b"top-secret-hook");

            let resp = apply_webhook_secret(
                api.clone(),
                admit(),
                Identifier::new("hook1").unwrap(),
                None,
            )
            .await
            .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);

            let resp = apply_printer(
                api.clone(),
                admit(),
                Identifier::new("prt1").unwrap(),
                Some(PrinterPolicy {
                    auto_pdf_directory: None,
                    auto_print: false,
                    auto_print_printer: None,
                }),
            )
            .await
            .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);

            let entries = api.audit.snapshot();
            let actions: Vec<&str> = entries.iter().map(|e| e.action.as_str()).collect();
            assert!(actions.contains(&"settings.credential.set"));
            assert!(actions.contains(&"settings.webhook_secret.set"));
            assert!(actions.contains(&"settings.webhook_secret.remove"));
            assert!(actions.contains(&"settings.printer_policy.set"));
            for entry in &entries {
                assert!(!entry.action.contains("top-secret"));
                assert!(
                    !entry
                        .target
                        .as_deref()
                        .unwrap_or("")
                        .contains("top-secret")
                );
            }
        });
    }

    #[test]
    fn load_os_root_ca_ders_builds_valid_host_trust_and_skips_garbage() {
        let os_ders = HostTrust::load_os_root_ca_ders();
        assert!(
            !os_ders.is_empty(),
            "host OS should provide at least one root CA certificate"
        );
        let mut mixed = vec![vec![0x00, 0x01, 0x02]];
        mixed.extend(os_ders.iter().cloned());
        assert!(HostTrust::from_der_list(&mixed, None).is_some());
        assert!(HostTrust::from_der_list(&os_ders, Some(&[0x00, 0x01])).is_none());
    }
}
