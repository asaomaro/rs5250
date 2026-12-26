use super::*;
use crate::settings::{Authentication, CommitStatus, WriteFault, initialize_accounts};
use std::{future::Future, path::PathBuf};
use tokio::{runtime, sync::oneshot};

const PASSWORD: &str = "synthetic-account-password";

fn key(text: &str) -> Identifier {
    Identifier::new(text).unwrap()
}

fn password(text: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(text.as_bytes().to_vec())
}

fn run<T>(future: impl Future<Output = T>) -> T {
    runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(future)
}

fn configured() -> (tempfile::TempDir, PathBuf, Authority) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("state");
    initialize_accounts(&root, key("admin"), PASSWORD.as_bytes()).unwrap();
    let store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
    let auth = Authority::authenticated(store).unwrap();
    (temp, root, auth)
}

fn mint_at(auth: &Authority, id: &Identifier, now: Instant) -> Login {
    let revision = auth.password_proof(id).unwrap().revision.unwrap();
    auth.issue_cookie(id, revision, now, &mut Vec::new())
        .unwrap()
}

fn mint(auth: &Authority, user: &str) -> Login {
    mint_at(auth, &key(user), Instant::now())
}

async fn create(auth: &Authority, admin: &Principal, user: &str, role: Role) {
    auth.begin_account_update(
        admin,
        AccountChange::Create {
            id: key(user),
            role,
            password: password(PASSWORD),
        },
    )
    .await
    .unwrap()
    .commit()
    .unwrap();
}

async fn bearer(auth: &Authority, admin: &Principal, user: &str) -> Credential {
    auth.begin_account_update(admin, AccountChange::IssueBearer { id: key(user) })
        .await
        .unwrap()
        .commit()
        .unwrap()
        .bearer
        .unwrap()
}

#[test]
fn local_mode_is_explicit_and_foreign_principals_and_creator_ids_fail() {
    let one = Authority::local().unwrap();
    let two = Authority::local().unwrap();
    let first = one.local_principal().unwrap();
    let second = two.local_principal().unwrap();
    assert!(matches!(one.actor(&first), Ok(Actor::Local)));
    assert!(matches!(two.actor(&first), Err(Error::InvalidCredential)));
    assert!(matches!(
        two.admit(&second, Some(first.grant())),
        Err(Error::InvalidCredential)
    ));
    assert!(matches!(two.list_accounts(&second), Err(Error::Forbidden)));
    let parent = tempfile::tempdir().unwrap();
    let store = SettingsStore::open(
        &parent.path().join("state"),
        Authentication::Authenticated,
        None,
    )
    .unwrap();
    assert!(matches!(
        Authority::authenticated(store),
        Err(Error::Settings(SettingsError::AccountsUninitialized))
    ));
}

#[test]
fn actual_login_accepts_password_and_unknown_uses_the_bounded_worker() {
    let (_tmp, _root, auth) = configured();
    run(async {
        assert!(auth.local_principal().is_none());
        let login = auth
            .login(key("admin"), password(PASSWORD))
            .await
            .result
            .unwrap();
        let wire = login.credential.to_hex();
        let parsed = Credential::parse(&wire).unwrap();
        let cookie = auth.authenticate(CredentialKind::Cookie, &parsed).unwrap();
        assert_eq!(cookie.grant(), login.principal.grant());
        assert!(
            matches!(auth.actor(&cookie), Ok(Actor::Administrator(id)) if id.as_str() == "admin")
        );
        assert!(matches!(
            auth.authenticate(CredentialKind::Bearer, &parsed),
            Err(Error::InvalidCredential)
        ));
        assert!(matches!(
            Credential::parse("B"),
            Err(Error::InvalidCredential)
        ));
        assert!(matches!(
            Credential::parse(&"A".repeat(64)),
            Err(Error::InvalidCredential)
        ));
        for (id, value) in [("admin", "synthetic-account-wrong"), ("unknown", PASSWORD)] {
            assert!(matches!(
                auth.login(key(id), password(value)).await.result,
                Err(Error::InvalidCredential)
            ));
        }
        let slots = auth
            .inner
            .kdf
            .clone()
            .try_acquire_many_owned(PASSWORD_WORKERS as u32)
            .unwrap();
        for id in ["admin", "unknown"] {
            assert!(matches!(
                auth.login(key(id), password(PASSWORD)).await.result,
                Err(Error::Busy)
            ));
        }
        drop(slots);
    });
}

#[test]
fn cancelling_a_waiter_does_not_release_a_running_kdf_slot() {
    let auth = Authority::local().unwrap();
    run(async {
        let (entered, started) = oneshot::channel();
        let (finish, blocking) = std::sync::mpsc::channel();
        let remaining_slot = auth.inner.kdf.clone().try_acquire_owned().unwrap();
        let worker_auth = auth.clone();
        let worker = tokio::spawn(async move {
            worker_auth
                .run_kdf(move || {
                    entered.send(()).unwrap();
                    blocking.recv().unwrap();
                    Ok(())
                })
                .await
        });
        started.await.unwrap();
        worker.abort();
        assert!(worker.await.unwrap_err().is_cancelled());
        assert!(matches!(auth.run_kdf(|| Ok(())).await, Err(Error::Busy)));
        finish.send(()).unwrap();
        drop(remaining_slot);
    });
}

#[test]
fn cookies_have_hard_per_subject_and_global_limits_and_expire_at_deadline() {
    let (_tmp, _root, auth) = configured();
    let now = Instant::now();
    let first = mint_at(&auth, &key("admin"), now);
    for _ in 1..USER_COOKIE_LIMIT {
        let _ = mint_at(&auth, &key("admin"), now);
    }
    let revision = auth
        .password_proof(&key("admin"))
        .unwrap()
        .revision
        .unwrap();
    assert!(matches!(
        auth.issue_cookie(&key("admin"), revision, now, &mut Vec::new()),
        Err(Error::Capacity)
    ));
    {
        let mut state = auth.state().unwrap();
        let sample = state.accounts.as_ref().unwrap().accounts[0].clone();
        for index in 0..COOKIE_LIMIT / USER_COOKIE_LIMIT {
            let account = crate::settings::accounts::Account {
                id: key(&format!("client-{index}")),
                ..sample.clone()
            };
            state.install_account(&account).unwrap();
            state.accounts.as_mut().unwrap().accounts.push(account);
        }
    }
    for index in 0..COOKIE_LIMIT / USER_COOKIE_LIMIT - 1 {
        for _ in 0..USER_COOKIE_LIMIT {
            let _ = mint_at(&auth, &key(&format!("client-{index}")), now);
        }
    }
    let unused = key("client-15");
    let revision = auth.password_proof(&unused).unwrap().revision.unwrap();
    assert!(matches!(
        auth.issue_cookie(&unused, revision, now, &mut Vec::new()),
        Err(Error::Capacity)
    ));
    assert!(
        auth.begin_expirations_at(now + COOKIE_LIFETIME - Duration::from_nanos(1))
            .unwrap()
            .is_empty()
    );
    let permit = auth.admit(&first.principal, None).unwrap();
    let expiry = now + COOKIE_LIFETIME;
    assert!(matches!(
        auth.state()
            .unwrap()
            .active(first.principal.grant(), expiry),
        Err(Error::InvalidCredential)
    ));
    let mut idle_expired = Vec::new();
    assert!(
        auth.issue_cookie(&unused, revision, expiry, &mut idle_expired)
            .is_ok()
    );
    assert_eq!(idle_expired.len(), COOKIE_LIMIT - 1);
    assert!(!idle_expired.contains(&first.principal.grant()));
    let mut expired = auth.begin_expirations_at(expiry).unwrap();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].grant(), first.principal.grant());
    assert!(matches!(
        auth.actor(&first.principal),
        Err(Error::InvalidCredential)
    ));
    drop(permit);
    expired.pop().unwrap().commit().unwrap();
}

#[test]
fn permit_pins_creator_and_publication_orders_against_logout() {
    let (_tmp, _root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "owner", Role::User).await;
        let owner = mint(&auth, "owner").principal;
        let unrelated = mint(&auth, "owner").principal;
        let permit = auth.admit(&admin, Some(owner.grant())).unwrap();
        let (sent, ready) = oneshot::channel();
        auth.publish(&admin, Some(owner.grant()), "first", sent)
            .unwrap();
        let change = auth.begin_logout(&owner).unwrap();
        assert_eq!(ready.await.unwrap(), "first");
        assert!(matches!(
            auth.admit(&admin, Some(owner.grant())),
            Err(Error::InvalidCredential)
        ));
        let (sent, hidden) = oneshot::channel();
        assert_eq!(
            auth.publish(&admin, Some(owner.grant()), "second", sent),
            Err(Error::InvalidCredential)
        );
        assert!(hidden.await.is_err());
        assert_eq!(
            change.wait_drained(tokio::time::Instant::now()).await,
            Err(Error::Busy)
        );
        let finish = async move {
            tokio::task::yield_now().await;
            drop(permit);
        };
        let ((), drained) = tokio::join!(
            finish,
            change.wait_drained(tokio::time::Instant::now() + Duration::from_secs(1))
        );
        assert_eq!(drained, Ok(()));
        change.commit().unwrap();
        assert!(auth.actor(&owner).is_err());
        assert!(matches!(auth.actor(&unrelated), Ok(Actor::User(_))));
    });
}

#[test]
fn token_updates_take_only_the_target_bearer_and_survive_restart() {
    let (_tmp, root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "user", Role::User).await;
        let user_cookie = mint(&auth, "user").principal;
        let old = bearer(&auth, &admin, "user").await;
        let old_principal = auth.authenticate(CredentialKind::Bearer, &old).unwrap();
        let admin_token = bearer(&auth, &admin, "admin").await;
        let admin_bearer = auth
            .authenticate(CredentialKind::Bearer, &admin_token)
            .unwrap();
        assert!(matches!(
            auth.begin_account_update(
                &admin_bearer,
                AccountChange::IssueBearer { id: key("admin") }
            )
            .await,
            Err(Error::Forbidden)
        ));
        assert!(matches!(
            auth.list_accounts(&user_cookie),
            Err(Error::Forbidden)
        ));
        let update = auth
            .begin_account_update(&admin, AccountChange::IssueBearer { id: key("user") })
            .await
            .unwrap();
        assert_eq!(update.affected_grants().unwrap(), [old_principal.grant()]);
        assert!(auth.actor(&old_principal).is_err());
        assert!(auth.actor(&user_cookie).is_ok());
        let fresh = update.commit().unwrap().bearer.unwrap();
        assert!(auth.authenticate(CredentialKind::Bearer, &old).is_err());
        assert!(auth.authenticate(CredentialKind::Bearer, &fresh).is_ok());
        assert!(
            auth.authenticate(CredentialKind::Bearer, &admin_token)
                .is_ok()
        );
        let listing = auth.list_accounts(&admin).unwrap();
        assert_eq!(listing.len(), 2);
        assert!(listing.iter().all(|account| account.has_bearer));
        drop(auth);
        let store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        let reloaded = Authority::authenticated(store).unwrap();
        assert!(
            reloaded
                .authenticate(CredentialKind::Bearer, &fresh)
                .is_ok()
        );
        assert!(reloaded.authenticate(CredentialKind::Bearer, &old).is_err());
        assert!(reloaded.actor(&user_cookie).is_err());
    });
}

#[test]
fn account_change_fails_closed_during_write_and_retains_old_state_on_failure() {
    let (_tmp, root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "user", Role::User).await;
        let cookie = mint(&auth, "user").principal;
        let revision = auth.password_proof(&key("user")).unwrap().revision.unwrap();
        let account_file = root.join("accounts.json");
        let baseline = std::fs::read(&account_file).unwrap();
        let storage = auth.inner.settings.as_ref().unwrap();
        storage
            .lock()
            .unwrap()
            .write_fault(Some(WriteFault::Replace));
        let change = auth
            .begin_account_update(
                &admin,
                AccountChange::SetRole {
                    id: key("user"),
                    role: Role::Administrator,
                },
            )
            .await
            .unwrap();
        assert!(auth.actor(&cookie).is_err());
        assert!(matches!(
            auth.issue_cookie(&key("user"), revision, Instant::now(), &mut Vec::new()),
            Err(Error::InvalidCredential)
        ));
        assert!(matches!(
            auth.begin_account_update(&admin, AccountChange::Delete { id: key("user") })
                .await,
            Err(Error::Busy)
        ));
        assert!(matches!(
            change.commit(),
            Err(Error::Settings(SettingsError::StorageUnavailable))
        ));
        assert!(matches!(auth.actor(&cookie), Ok(Actor::User(_))));
        assert_eq!(std::fs::read(&account_file).unwrap(), baseline);
        storage
            .lock()
            .unwrap()
            .write_fault(Some(WriteFault::DirectorySync));
        let result = auth
            .begin_account_update(
                &admin,
                AccountChange::SetRole {
                    id: key("user"),
                    role: Role::Administrator,
                },
            )
            .await
            .unwrap()
            .commit()
            .unwrap();
        assert_eq!(result.storage, CommitStatus::DirectorySyncUnconfirmed);
        assert_eq!(result.retired, [cookie.grant()]);
        assert!(auth.actor(&cookie).is_err());
        assert!(matches!(
            auth.issue_cookie(&key("user"), revision, Instant::now(), &mut Vec::new()),
            Err(Error::InvalidCredential)
        ));
        assert!(matches!(
            auth.actor(&mint(&auth, "user").principal),
            Ok(Actor::Administrator(_))
        ));
        assert_ne!(std::fs::read(account_file).unwrap(), baseline);
    });
}

#[test]
fn self_updates_drain_other_operations_without_own_deadlock_and_keep_an_admin() {
    let (_tmp, _root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        for change in [
            AccountChange::Delete { id: key("admin") },
            AccountChange::SetRole {
                id: key("admin"),
                role: Role::User,
            },
        ] {
            assert!(matches!(
                auth.begin_account_update(&admin, change).await,
                Err(Error::Settings(SettingsError::InvalidStorage))
            ));
        }
        let permit = auth.admit(&admin, None).unwrap();
        let change = auth
            .begin_account_update(
                &admin,
                AccountChange::SetPassword {
                    id: key("admin"),
                    password: password("synthetic-password-replacement"),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            change.wait_drained(tokio::time::Instant::now()).await,
            Err(Error::Busy)
        );
        drop(permit);
        change
            .wait_drained(tokio::time::Instant::now())
            .await
            .unwrap();
        change.commit().unwrap();
        assert!(auth.actor(&admin).is_err());
        assert!(matches!(
            auth.login(key("admin"), password(PASSWORD)).await.result,
            Err(Error::InvalidCredential)
        ));
        assert!(
            auth.login(key("admin"), password("synthetic-password-replacement"))
                .await
                .result
                .is_ok()
        );
    });
}

#[test]
fn password_proof_from_deleted_account_cannot_mint_after_recreation() {
    let (_tmp, _root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "user", Role::User).await;
        let user = key("user");
        let revision = auth.password_proof(&user).unwrap().revision.unwrap();
        auth.begin_account_update(&admin, AccountChange::Delete { id: user.clone() })
            .await
            .unwrap()
            .commit()
            .unwrap();
        create(&auth, &admin, "user", Role::User).await;
        assert!(matches!(
            auth.issue_cookie(&user, revision, Instant::now(), &mut Vec::new()),
            Err(Error::InvalidCredential)
        ));
    });
}

#[test]
fn timeout_quarantine_releases_writer_only_and_never_retries_the_update() {
    let (_tmp, root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "user", Role::User).await;
        let user = mint(&auth, "user").principal;
        let permit = auth.admit(&user, None).unwrap();
        let account_file = root.join("accounts.json");
        let baseline = std::fs::read(&account_file).unwrap();
        let change = auth
            .begin_account_update(
                &admin,
                AccountChange::SetRole {
                    id: key("user"),
                    role: Role::Administrator,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            change.wait_drained(tokio::time::Instant::now()).await,
            Err(Error::Busy)
        );
        change.quarantine().unwrap();
        assert_eq!(std::fs::read(&account_file).unwrap(), baseline);
        assert!(matches!(
            auth.begin_account_update(&admin, AccountChange::Delete { id: key("user") })
                .await,
            Err(Error::Busy)
        ));
        auth.resume_drained_quarantines().unwrap();
        assert!(auth.actor(&user).is_err());
        let revision = auth.password_proof(&key("user")).unwrap().revision.unwrap();
        assert!(matches!(
            auth.issue_cookie(&key("user"), revision, Instant::now(), &mut Vec::new()),
            Err(Error::InvalidCredential)
        ));
        create(&auth, &admin, "other-user", Role::User).await;
        assert!(auth.actor(&user).is_err());
        drop(permit);
        auth.resume_drained_quarantines().unwrap();
        assert!(matches!(auth.actor(&user), Ok(Actor::User(_))));
        assert!(
            auth.list_accounts(&admin)
                .unwrap()
                .iter()
                .any(|account| account.id.as_str() == "user" && account.role == Role::User)
        );
    });
}

#[test]
fn regular_user_can_manage_own_bearer_and_password_but_cannot_touch_others() {
    let (_tmp, _root, auth) = configured();
    run(async {
        let admin = mint(&auth, "admin").principal;
        create(&auth, &admin, "alice", Role::User).await;
        create(&auth, &admin, "bob", Role::User).await;

        let alice_cookie = mint(&auth, "alice").principal;

        // Regular user can issue own bearer token via cookie.
        let issued = auth
            .begin_account_update(
                &alice_cookie,
                AccountChange::IssueBearer { id: key("alice") },
            )
            .await
            .unwrap()
            .commit()
            .unwrap()
            .bearer
            .unwrap();
        let alice_bearer = auth
            .authenticate(CredentialKind::Bearer, &issued)
            .unwrap();
        assert!(auth.has_own_bearer(&alice_cookie).unwrap());

        // Issuing a bearer while authenticated with that same bearer is still forbidden.
        assert!(matches!(
            auth.begin_account_update(
                &alice_bearer,
                AccountChange::IssueBearer { id: key("alice") },
            )
            .await,
            Err(Error::Forbidden)
        ));

        // Regular user can revoke own bearer token.
        auth.begin_account_update(
            &alice_cookie,
            AccountChange::RevokeBearer { id: key("alice") },
        )
        .await
        .unwrap()
        .commit()
        .unwrap();
        assert!(!auth.has_own_bearer(&alice_cookie).unwrap());
        assert!(auth.authenticate(CredentialKind::Bearer, &issued).is_err());

        // Regular user CANNOT touch another user's account (bearer, password, role, delete, create).
        for forbidden in [
            AccountChange::IssueBearer { id: key("bob") },
            AccountChange::RevokeBearer { id: key("bob") },
            AccountChange::SetPassword {
                id: key("bob"),
                password: password("synthetic-replacement-pw"),
            },
            AccountChange::SetRole {
                id: key("alice"),
                role: Role::Administrator,
            },
            AccountChange::SetRole {
                id: key("bob"),
                role: Role::Administrator,
            },
            AccountChange::Delete { id: key("alice") },
            AccountChange::Delete { id: key("bob") },
            AccountChange::Create {
                id: key("charlie"),
                role: Role::User,
                password: password("synthetic-replacement-pw"),
            },
        ] {
            assert!(matches!(
                auth.begin_account_update(&alice_cookie, forbidden).await,
                Err(Error::Forbidden)
            ));
        }

        // Regular user can change own password; old cookie is retired and new password works.
        let pw_update = auth
            .begin_account_update(
                &alice_cookie,
                AccountChange::SetPassword {
                    id: key("alice"),
                    password: password("alice-new-strong-password"),
                },
            )
            .await
            .unwrap();
        let result = pw_update.commit().unwrap();
        assert!(result.retired.contains(&alice_cookie.grant()));
        assert!(auth.actor(&alice_cookie).is_err());
        assert!(matches!(
            auth.login(key("alice"), password(PASSWORD)).await.result,
            Err(Error::InvalidCredential)
        ));
        assert!(
            auth.login(key("alice"), password("alice-new-strong-password"))
                .await
                .result
                .is_ok()
        );
    });
}
