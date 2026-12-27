use super::{Api, ApiError, access::Access, commit_label, decode, json};
use crate::{
    authority::{AccountChange, Error, Principal, Role, UpdateResult},
    settings::{Actor, Identifier},
};
use axum::{
    Extension, Router,
    extract::{Path, Request, State, rejection::PathRejection},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/accounts", get(list).post(create))
        .route("/accounts/{id}", delete(remove))
        .route("/accounts/{id}/role", patch(set_role))
        .route("/accounts/{id}/password", patch(set_password))
        .route(
            "/accounts/{id}/bearer",
            post(change_bearer).delete(change_bearer),
        )
        .route("/me/token", post(change_my_bearer).delete(change_my_bearer))
        .route(
            "/me/password",
            put(change_my_password).patch(change_my_password),
        )
        .with_state(api)
}

#[derive(Serialize)]
struct AccountView {
    id: Identifier,
    role: Role,
    has_bearer: bool,
}

async fn list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let actor = access.require()?;
    let accounts: Vec<_> = api
        .authority
        .list_accounts(&actor)?
        .into_iter()
        .map(|account| AccountView {
            id: account.id,
            role: account.role,
            has_bearer: account.has_bearer,
        })
        .collect();
    Ok(api.publish(&actor, json(StatusCode::OK, accounts)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAccount {
    id: Identifier,
    role: Role,
    password: String,
}

async fn create(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Result<Response, ApiError> {
    let actor = administrator(&api, access)?;
    let actor_identity = api.authority.actor(&actor)?;
    let NewAccount { id, role, password } = decode(request).await?;
    let target_id = id.as_str().to_owned();
    let res = update(
        api.clone(),
        actor,
        AccountChange::Create {
            id,
            role,
            password: Zeroizing::new(password.into_bytes()),
        },
    )
    .await;
    record_account_audit(&api, &actor_identity, "account.create", target_id, &res);
    res
}

type AccountPath = Result<Path<Identifier>, PathRejection>;

fn account_id(path: AccountPath) -> Result<Identifier, ApiError> {
    path.map(|Path(id)| id).map_err(|_| ApiError::BadRequest)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewRole {
    role: Role,
}

async fn set_role(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    id: AccountPath,
    request: Request,
) -> Result<Response, ApiError> {
    let actor = administrator(&api, access)?;
    let actor_identity = api.authority.actor(&actor)?;
    let id = account_id(id)?;
    let target_id = id.as_str().to_owned();
    let NewRole { role } = decode(request).await?;
    let res = update(api.clone(), actor, AccountChange::SetRole { id, role }).await;
    record_account_audit(&api, &actor_identity, "account.role", target_id, &res);
    res
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewPassword {
    password: String,
}

async fn set_password(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    id: AccountPath,
    request: Request,
) -> Result<Response, ApiError> {
    let actor = administrator(&api, access)?;
    let actor_identity = api.authority.actor(&actor)?;
    let id = account_id(id)?;
    let target_id = id.as_str().to_owned();
    let NewPassword { password } = decode(request).await?;
    let res = update(
        api.clone(),
        actor,
        AccountChange::SetPassword {
            id,
            password: Zeroizing::new(password.into_bytes()),
        },
    )
    .await;
    record_account_audit(&api, &actor_identity, "account.password", target_id, &res);
    res
}

async fn remove(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    id: AccountPath,
) -> Result<Response, ApiError> {
    let actor = administrator(&api, access)?;
    let actor_identity = api.authority.actor(&actor)?;
    let id = account_id(id)?;
    let target_id = id.as_str().to_owned();
    let res = update(api.clone(), actor, AccountChange::Delete { id }).await;
    record_account_audit(&api, &actor_identity, "account.delete", target_id, &res);
    res
}

async fn change_bearer(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    id: AccountPath,
    method: Method,
) -> Result<Response, ApiError> {
    let actor = administrator(&api, access)?;
    let actor_identity = api.authority.actor(&actor)?;
    let id = account_id(id)?;
    let target_id = id.as_str().to_owned();
    let (action, change) = if method == Method::POST {
        ("account.bearer.issue", AccountChange::IssueBearer { id })
    } else {
        ("account.bearer.revoke", AccountChange::RevokeBearer { id })
    };
    let res = update(api.clone(), actor, change).await;
    record_account_audit(&api, &actor_identity, action, target_id, &res);
    res
}

/// Self-service Bearer token issue/rotate (`POST /api/me/token`) and revoke (`DELETE /api/me/token`).
async fn change_my_bearer(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    method: Method,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor_identity = api.authority.actor(&principal)?;
    let id = match &actor_identity {
        Actor::User(id) | Actor::Administrator(id) => id.clone(),
        Actor::Local => return Err(ApiError::Forbidden),
    };
    let target_id = id.as_str().to_owned();
    let (action, change) = if method == Method::POST {
        ("me.bearer.issue", AccountChange::IssueBearer { id })
    } else {
        ("me.bearer.revoke", AccountChange::RevokeBearer { id })
    };
    let res = update(api.clone(), principal, change).await;
    record_account_audit(&api, &actor_identity, action, target_id, &res);
    res
}

/// Self-service password change (`PUT /api/me/password` and `PATCH /api/me/password`).
async fn change_my_password(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor_identity = api.authority.actor(&principal)?;
    let id = match &actor_identity {
        Actor::User(id) | Actor::Administrator(id) => id.clone(),
        Actor::Local => return Err(ApiError::Forbidden),
    };
    let NewPassword { password } = decode(request).await?;
    let password_bytes = Zeroizing::new(password.into_bytes());
    crate::settings::accounts::validate_password(&password_bytes)
        .map_err(|_| ApiError::InvalidPassword)?;
    let target_id = id.as_str().to_owned();
    let res = update(
        api.clone(),
        principal,
        AccountChange::SetPassword {
            id,
            password: password_bytes,
        },
    )
    .await;
    record_account_audit(&api, &actor_identity, "me.password", target_id, &res);
    res
}

fn record_account_audit(
    api: &Api,
    actor: &Actor,
    action: &str,
    target_id: String,
    result: &Result<Response, ApiError>,
) {
    let outcome = match result {
        Ok(resp) if resp.status().is_success() => "ok",
        _ => "error",
    };
    api.audit.record(actor, action, Some(target_id), outcome);
}

fn administrator(api: &Api, access: Access) -> Result<Principal, ApiError> {
    let principal = access.require()?;
    if matches!(api.authority.actor(&principal)?, Actor::Administrator(_)) {
        Ok(principal)
    } else {
        Err(ApiError::Forbidden)
    }
}

async fn update(api: Api, actor: Principal, change: AccountChange) -> Result<Response, ApiError> {
    let (complete, finished) = oneshot::channel();
    tokio::spawn(async move {
        let reply = match persist(&api, &actor, change).await {
            Ok(updated) if updated.retired.contains(&actor.grant()) => {
                // A self-change revoked this request. Its fixed acknowledgment contains no
                // protected data or replacement credential. Unrelated revocations still
                // use the publication check below.
                let _ = complete.send(StatusCode::NO_CONTENT.into_response());
                return;
            }
            Ok(updated) => update_reply(updated),
            Err(error) => error.into_response(),
        };
        let _ = api.authority.publish(&actor, None, reply, complete);
    });
    // A dropped channel with a running task means the actor's proof stopped at publication.
    finished.await.map_err(|_| ApiError::Unauthorized)
}

async fn persist(
    api: &Api,
    actor: &Principal,
    change: AccountChange,
) -> Result<UpdateResult, ApiError> {
    let update = api.authority.begin_account_update(actor, change).await?;
    let affected = update.affected_grants()?;
    match api
        .drain(&affected, |deadline| update.wait_drained(deadline))
        .await
    {
        Ok(()) => {}
        Err(Error::Busy) => {
            update.quarantine()?;
            return Err(ApiError::Unavailable);
        }
        Err(error) => return Err(error.into()),
    }
    let lease = api.writes.admit()?;
    let result = tokio::task::spawn_blocking(move || {
        let _lease = lease;
        update.commit()
    })
    .await
    .map_err(|_| ApiError::Unavailable)??;
    api.retire_grants(&result.retired);
    Ok(result)
}

#[derive(Serialize)]
struct Applied<'a> {
    storage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    bearer: Option<&'a str>,
}

fn update_reply(updated: UpdateResult) -> Response {
    let storage = commit_label(updated.storage);
    let bearer = updated.bearer.map(|credential| credential.to_hex());
    json(
        StatusCode::OK,
        Applied {
            storage,
            bearer: bearer.as_deref().map(String::as_str),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authority::{Authority, CredentialKind},
        settings::{Authentication, SettingsStore, initialize_accounts},
    };
    use std::{future::Future, time::Duration};

    const PASSWORD: &str = "synthetic-adapter-password";

    fn run(future: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future);
    }

    fn id(text: &str) -> Identifier {
        Identifier::new(text).unwrap()
    }

    fn password() -> Zeroizing<Vec<u8>> {
        Zeroizing::new(PASSWORD.as_bytes().to_vec())
    }

    async fn application() -> (tempfile::TempDir, Api, Principal) {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        initialize_accounts(&state, id("bootstrap-admin"), PASSWORD.as_bytes()).unwrap();
        let store = SettingsStore::open(&state, Authentication::Authenticated, None).unwrap();
        let auth = Authority::authenticated(store).unwrap();
        let principal = auth
            .login(id("bootstrap-admin"), password())
            .await
            .result
            .unwrap()
            .principal;
        let api = Api::new(
            "127.0.0.1:49000".parse().unwrap(),
            auth,
            Default::default(),
            None,
        );
        let create = AccountChange::Create {
            id: id("sample"),
            role: Role::User,
            password: password(),
        };
        persist(&api, &principal, create).await.unwrap();
        (root, api, principal)
    }

    async fn until(mut condition: impl FnMut() -> bool) {
        tokio::time::timeout(Duration::from_secs(2), async {
            while !condition() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[test]
    fn the_native_update_owner_survives_an_abandoned_http_request() {
        run(async {
            let (_root, api, admin) = application().await;
            let target = api
                .authority
                .login(id("sample"), password())
                .await
                .result
                .unwrap()
                .principal;
            let held = api.authority.admit(&target, None).unwrap();
            let response = tokio::spawn(update(
                api.clone(),
                admin.clone(),
                AccountChange::SetRole {
                    id: id("sample"),
                    role: Role::Administrator,
                },
            ));
            until(|| api.authority.actor(&target).is_err()).await;
            response.abort();
            assert!(response.await.unwrap_err().is_cancelled());
            drop(held);
            until(|| {
                api.authority
                    .list_accounts(&admin)
                    .unwrap()
                    .iter()
                    .any(|account| {
                        account.id.as_str() == "sample" && account.role == Role::Administrator
                    })
            })
            .await;
            assert!(api.authority.actor(&target).is_err());
        });
    }

    #[test]
    fn an_issuing_administrator_who_logs_out_cannot_receive_the_new_bearer() {
        run(async {
            let (_root, api, admin) = application().await;
            let old = persist(
                &api,
                &admin,
                AccountChange::IssueBearer { id: id("sample") },
            )
            .await
            .unwrap()
            .bearer
            .unwrap();
            let target = api
                .authority
                .authenticate(CredentialKind::Bearer, &old)
                .unwrap();
            let held = api.authority.admit(&target, None).unwrap();
            let response = tokio::spawn(update(
                api.clone(),
                admin.clone(),
                AccountChange::IssueBearer { id: id("sample") },
            ));
            until(|| api.authority.actor(&target).is_err()).await;
            let revoke = api.authority.begin_logout(&admin).unwrap();
            drop(held);
            let reply = response.await.unwrap().unwrap_err().into_response();
            assert_eq!(reply.status(), StatusCode::UNAUTHORIZED);
            let json = axum::body::to_bytes(reply.into_body(), 1024).await.unwrap();
            assert!(
                serde_json::from_slice::<serde_json::Value>(&json)
                    .unwrap()
                    .get("bearer")
                    .is_none()
            );
            revoke.commit().unwrap();
            assert!(
                api.authority
                    .authenticate(CredentialKind::Bearer, &old)
                    .is_err()
            );
        });
    }

    #[test]
    fn retirement_timeout_leaves_the_document_and_keeps_the_grant_stopped() {
        run(async {
            let (root, api, admin) = application().await;
            let actor = api
                .authority
                .login(id("sample"), password())
                .await
                .result
                .unwrap()
                .principal;
            let never_settled = api.authority.admit(&actor, None).unwrap();
            let path = root.path().join("state/accounts.json");
            let baseline = std::fs::read(&path).unwrap();
            tokio::time::pause();
            let changed = persist(&api, &admin, AccountChange::Delete { id: id("sample") }).await;
            assert!(matches!(changed, Err(ApiError::Unavailable)));
            assert_eq!(std::fs::read(&path).unwrap(), baseline);
            assert!(api.authority.actor(&actor).is_err());
            api.authority.resume_drained_quarantines().unwrap();
            assert!(api.authority.actor(&actor).is_err());
            drop(never_settled);
            api.authority.resume_drained_quarantines().unwrap();
            assert!(matches!(api.authority.actor(&actor), Ok(Actor::User(_))));
            assert_eq!(std::fs::read(&path).unwrap(), baseline);
        });
    }
}
