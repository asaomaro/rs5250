//! Authorized HTTP gateway for native IBM i Host Server operations (`/api/host/*`).
//! Registers cancellation before `Authority::admit` and drops hostserver sockets before releasing permits.
mod base64;
mod error;
mod extended;
mod ops;
mod services;

pub(super) use extended::{
    dtaq_clear, dtaq_create, dtaq_delete, host_action, ifs_delete, ifs_limits, ifs_mkdir,
    ifs_rename, ifs_write, list_members, pcml_call, pcml_parse, program_call, spool_delete,
    spool_html, spool_pdf, sql_explain, sql_plans,
};
pub(super) use ops::{attributes, signon_verify};
pub(super) use services::{
    command, dtaq_attributes, dtaq_receive, dtaq_send, ifs_list, ifs_read, list_jobs,
    list_objects, list_spools, list_users, spool_read, sql_query,
};

use super::{Api, ApiError, access::Access, decode_with_limit, json, settings};
use crate::{authority::GrantId, settings::Identifier};
use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use error::HostApiError;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    future::Future,
    sync::{Arc, Mutex},
};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, watch};

const MAX_HOST_BODY: usize = 1024 * 1024;
const MAX_HOST_OPERATIONS: usize = 16;

/// Tracks in-flight hostserver operations for bounded concurrency and grant/shutdown cancellation.
pub(in crate::application) struct Registry {
    slots: Arc<Semaphore>,
    state: Mutex<RegistryState>,
    idle: Arc<Notify>,
}

struct RegistryState {
    next_id: u64,
    shutdown: bool,
    active: BTreeMap<u64, (GrantId, watch::Sender<bool>)>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_HOST_OPERATIONS)),
            state: Mutex::new(RegistryState {
                next_id: 1,
                shutdown: false,
                active: BTreeMap::new(),
            }),
            idle: Arc::new(Notify::new()),
        }
    }
}

impl Registry {
    fn acquire_slot(&self) -> Result<OwnedSemaphorePermit, ApiError> {
        self.slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| ApiError::Capacity)
    }

    fn register(
        self: &Arc<Self>,
        grant: GrantId,
    ) -> Result<(OperationGuard, watch::Receiver<bool>), ApiError> {
        let mut state = self.state.lock().map_err(|_| ApiError::Unavailable)?;
        if state.shutdown {
            return Err(ApiError::Unavailable);
        }
        let id = state.next_id;
        state.next_id = state.next_id.checked_add(1).ok_or(ApiError::Unavailable)?;
        let (sender, receiver) = watch::channel(false);
        state.active.insert(id, (grant, sender));
        Ok((
            OperationGuard {
                registry: Arc::clone(self),
                id,
            },
            receiver,
        ))
    }

    /// Signal cancellation for every in-flight host operation owned by any of the given grants.
    pub(in crate::application) fn cancel(&self, ids: &[GrantId]) {
        if ids.is_empty() {
            return;
        }
        if let Ok(state) = self.state.lock() {
            for (grant, sender) in state.active.values() {
                if ids.contains(grant) {
                    let _ = sender.send(true);
                }
            }
        }
    }

    /// Reject new host operations, cancel all in-flight operations, and await their settlement.
    pub(in crate::application) async fn shutdown(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let Ok(mut state) = self.state.lock() else {
                    return;
                };
                state.shutdown = true;
                for (_, sender) in state.active.values() {
                    let _ = sender.send(true);
                }
                if state.active.is_empty() {
                    return;
                }
            }
            notified.await;
        }
    }

    fn remove(&self, id: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.active.remove(&id);
            if state.active.is_empty() {
                self.idle.notify_waiters();
            }
        }
    }
}

struct OperationGuard {
    registry: Arc<Registry>,
    id: u64,
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        self.registry.remove(self.id);
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/host/attributes", post(ops::attributes))
        .route("/host/signon/verify", post(ops::signon_verify))
        .route("/host/command", post(services::command))
        .route("/host/lists/objects", post(services::list_objects))
        .route("/host/lists/users", post(services::list_users))
        .route("/host/lists/jobs", post(services::list_jobs))
        .route("/host/lists/spools", post(services::list_spools))
        .route("/host/sql/query", post(services::sql_query))
        .route("/host/ifs/list", post(services::ifs_list))
        .route("/host/ifs/read", post(services::ifs_read))
        .route("/host/spool/read", post(services::spool_read))
        .route("/host/dtaq/attributes", post(services::dtaq_attributes))
        .route("/host/dtaq/send", post(services::dtaq_send))
        .route("/host/dtaq/receive", post(services::dtaq_receive))
        .route("/host/dtaq/create", post(extended::dtaq_create))
        .route("/host/dtaq/clear", post(extended::dtaq_clear))
        .route("/host/dtaq/delete", post(extended::dtaq_delete))
        .route("/host/ifs/limits", get(extended::ifs_limits))
        .route("/host/ifs/write", post(extended::ifs_write))
        .route("/host/ifs/mkdir", post(extended::ifs_mkdir))
        .route("/host/ifs/rename", post(extended::ifs_rename))
        .route("/host/ifs/delete", post(extended::ifs_delete))
        .route("/host/ifs/zip", post(extended::ifs_zip))
        .route("/host/spool/html", post(extended::spool_html))
        .route("/host/spool/pdf", post(extended::spool_pdf))
        .route("/host/spool/delete", post(extended::spool_delete))
        .route("/host/spool/message", post(extended::spool_message))
        .route("/host/spool/answer", post(extended::spool_answer))
        .route("/host/spool/attributes", post(extended::spool_attributes))
        .route("/host/action", post(extended::host_action))
        .route("/host/command/template", post(extended::command_template))
        .route("/host/command/run", post(extended::command_run))
        .route("/host/program", post(extended::program_call))
        .route("/host/service-program", post(extended::service_program_call))
        .route("/host/pcml/parse", post(extended::pcml_parse))
        .route("/host/pcml/call", post(extended::pcml_call))
        .route("/host/sql/explain", post(extended::sql_explain))
        .route("/host/plans", post(extended::sql_plans))
        .route("/host/upload", post(extended::sql_upload))
        .route("/host/lists/members", post(extended::list_members))
        .route("/host/messages/list", post(extended::messages_list))
        .route("/host/messages/send", post(extended::messages_send))
        .route("/host/messages/reply", post(extended::messages_reply))
        .route("/host/messages/clear", post(extended::messages_clear))
        .route("/host/messages/remove", post(extended::messages_remove))
        .with_state(api)
}

/// Common request execution pipeline enforcing auth, concurrency, target resolution,
/// register-before-admit cancellation, inner-scope socket drop, and `Api::publish` gating.
async fn execute_host_op<Req, Resp, F, Fut>(
    api: Api,
    access: Access,
    request: Request,
    target_info: impl FnOnce(&Req) -> Result<(Identifier, settings::Selection, bool), HostApiError>,
    run: F,
) -> Response
where
    Req: DeserializeOwned,
    Resp: Serialize,
    F: FnOnce(Req, settings::HostTarget) -> Fut,
    Fut: Future<Output = Result<Resp, HostApiError>>,
{
    let response = execute_host_op_inner(&api, access, request, target_info, run).await;
    no_store(response)
}

async fn execute_host_op_inner<Req, Resp, F, Fut>(
    api: &Api,
    access: Access,
    request: Request,
    target_info: impl FnOnce(&Req) -> Result<(Identifier, settings::Selection, bool), HostApiError>,
    run: F,
) -> Response
where
    Req: DeserializeOwned,
    Resp: Serialize,
    F: FnOnce(Req, settings::HostTarget) -> Fut,
    Fut: Future<Output = Result<Resp, HostApiError>>,
{
    let principal = match access.require() {
        Ok(principal) => principal,
        Err(error) => return error.into_response(),
    };
    let _slot = match api.host.acquire_slot() {
        Ok(slot) => slot,
        Err(error) => return error.into_response(),
    };
    let action = request.uri().path().to_owned();
    let body: Req = match decode_with_limit(request, MAX_HOST_BODY).await {
        Ok(body) => body,
        Err(error) => return error.into_response(),
    };
    let (system_id, selection, use_stored_credential) = match target_info(&body) {
        Ok(info) => info,
        Err(error) => return api.publish(&principal, error.into_response()),
    };
    let target_system = system_id.as_str().to_owned();
    let target = match settings::resolve_host_target(
        api,
        &principal,
        selection,
        system_id,
        use_stored_credential,
    )
    .await
    {
        Ok(target) => target,
        Err(error) => return api.publish(&principal, error.into_response()),
    };

    // Register cancellation BEFORE Authority::admit so drain/shutdown cannot miss an admitted operation.
    let (_guard, mut cancel_rx) = match api.host.register(principal.grant()) {
        Ok(pair) => pair,
        Err(error) => return api.publish(&principal, error.into_response()),
    };
    let _permit = match api.authority.admit(&principal, None) {
        Ok(permit) => permit,
        Err(error) => return api.publish(&principal, ApiError::from(error).into_response()),
    };

    // Execute in an inner scope so the hostserver client/socket always drops BEFORE `_permit` and `_guard`.
    let outcome: Result<Resp, HostApiError> = {
        if *cancel_rx.borrow() {
            Err(HostApiError::Cancelled)
        } else {
            tokio::select! {
                biased;
                _ = cancel_rx.wait_for(|&cancelled| cancelled) => Err(HostApiError::Cancelled),
                result = run(body, target) => result,
            }
        }
    };

    if let Ok(actor) = api.authority.actor(&principal) {
        api.audit.record(
            &actor,
            &action,
            Some(target_system),
            if outcome.is_ok() { "ok" } else { "error" },
        );
    }

    let reply = match outcome {
        Ok(value) => json(StatusCode::OK, value),
        Err(error) => error.into_response(),
    };
    api.publish(&principal, reply)
}

fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}
