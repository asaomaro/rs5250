# Research: 20261212-native-host-api

## 1. Existing Server Architecture (`crates/server`)
- **HTTP boundary (`crates/server/src/application/mod.rs`, `access.rs`)**:
  - `Api::routes` mounts domain routers under `/api/*` with `middleware::from_fn_with_state(self.clone(), access::check)`.
  - `access::check` validates loopback `Host`/`Origin` and CSRF for non-`GET`/`HEAD`/`OPTIONS` methods and injects `Extension<Access>` (`Access::require()` returns `Principal` or `ApiError::Unauthorized`).
  - `Api::drain(ids, wait)`, `Api::retire_grants(ids)`, and `Api::shutdown()` coordinate cancellation of active terminal/printer operations before `Authority` commits cookie revocation/logout or server exit.
  - `Api::publish(&principal, reply)` gates response publication through `Authority::publish_many` so a revoked grant cannot observe a completed response.
- **Settings & Trust (`crates/server/src/application/settings.rs`, `settings/store.rs`, `settings/access.rs`)**:
  - `HostTrust` currently holds `tn5250`, `tn3270`, and `vt` `TlsTrust` built from `--host-ca-der`. Adding `hostserver: ts5250_hostserver::client::TlsTrust` integrates seamlessly with `HostTrust::from_der`.
  - `SettingsStore::configuration(actor, scope)` enforces `Authentication::authorize(actor, scope)` (`Local`: `Shared | LocalPersonal`; `Authenticated`: `Administrator` -> `Shared | Owned(_)`, `User(u)` -> `Owned(u)` only).
  - `SettingsStore::resolve_shared_credential(actor, system_id, provider)` enforces `Scope::Shared` authorization and handles both `Credential::Ciphertext` (returning `MissingKey` / `SecretAuthentication` on key failure) and `Credential::Environment(name)` (invoking `provider(name)` and returning `SecretUnavailable` if unset).
  - `System.endpoint` contains `{ host, port, security }`. `port` is the terminal port (e.g. 23/992) and must be ignored by hostserver APIs, which use portmapper discovery (449) unless explicit numeric hostserver port overrides are supplied.

## 2. Hostserver Client Surface (`crates/hostserver`, `features = ["client"]`)
- **Crate dependency**: `crates/server/Cargo.toml` currently lists `ts5250-hostserver` only under `[dev-dependencies]`. Moving `ts5250-hostserver = { path = "../hostserver", features = ["client"] }` to `[dependencies]` keeps `ts5250-hostserver`'s own default/pure feature free of I/O dependencies.
- **Configuration & bootstrap (`client/config.rs`, `client/mod.rs`)**:
  - `Host::new(endpoint.host())`, `ClientConfig::plaintext(host)` / `ClientConfig::tls(host, trust)` with `.with_mapper_port`, `.with_signon_port`, `.with_service_port`, `.with_timeouts(Timeouts::new(...))`.
  - `Client::prepare(config)` synchronously validates config/DNS/OS RNG; `client.attributes()`, `client.verify_signon(credentials, None)`, and `client.connect(service, credentials, None)` run async on Tokio.
  - `Credentials::new(user, password)` consumes UTF-8/UTF-16 credential text and zeroizes secrets internally.
  - `ClientError` carries safe fixed fields: `kind() -> ClientErrorKind`, `phase() -> Phase`, `delivery() -> Delivery`, `host_return_code() -> Option<u32>`.
- **Services**:
  - **Command / QGY (`client/command.rs`, `command/lists.rs`)**: `CommandClient::open(conn, CommandOptions::default().with_timeout(timeout)?)` -> `run_command(cmd, message_option)`, `list_objects(query, opts)`, `list_users(query, opts)`, `list_jobs(query, opts)`, `list_spooled_files(query, opts)`, `close()`.
  - **Database (`client/database/mod.rs`)**: `Database::open(conn, DatabaseOptions::default(), deadline)` -> `prepare(SqlText, StatementKind, deadline)`, `start_execute(stmt, &[]).run(deadline)`, `start_fetch(result, rows).run(deadline)` loop up to max rows, `close_result`, `close_statement`, `close`.
  - **IFS (`client/ifs.rs`)**: `IfsClient::open(conn, IfsOptions::default().with_timeout(timeout)?)` -> `list_directory(&path, IfsListOptions)`, `read_text(&path, IfsTextOptions)` / `read_bytes(&path, IfsReadOptions)`, `close()`.
  - **Print (`client/print.rs`)**: `PrintClient::open(conn, PrintOptions::default().with_timeout(timeout)?)` -> `read_spooled_file(id, SpoolReadOptions)` (bounded bytes/chunks), `close()`.
  - **Data Queue (`client/data_queue.rs`)**: `DataQueueClient::open(conn, DataQueueOptions::new(ccsid)?.with_timeout(timeout)?)` -> `attributes(&name)`, `send(&name, ...)`, `receive(&name, selector, wait)`, `close()`.

## 3. Loopback Verification Fixtures
- `crates/hostserver/tests/` already demonstrates building minimal loopback synthetic TCP/TLS servers for mapper, signon, command, QGY lists, database, IFS, print, and data queue protocols using `rustls` and `tokio::net::TcpListener`.
- In `crates/server/tests/`, we can construct self-contained loopback synthetic hostserver peers (plaintext and TLS with `rcgen`/existing DER test cert) and exercise real `ts5250-server` HTTP requests end-to-end across all 14 `/api/host/*` endpoints plus auth, TLS, cancellation, timeout, concurrency, and secrecy checks.
