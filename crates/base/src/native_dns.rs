//! Each lookup owns resolver background tasks. Keeping Client alive cannot keep a cancelled lookup alive.
use hickory_resolver::{
    Resolver,
    config::{LookupIpStrategy, ProtocolConfig, ResolveHosts, ResolverConfig, ResolverOpts},
    net::runtime::{DnsUdpSocket, RuntimeProvider, Spawn, TokioRuntimeProvider},
};
use std::{
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::Duration,
};
use tokio::{sync::Notify, task::JoinSet, time::Instant};

/// Prepared system nameservers contain neither search suffixes nor a running resolver.
#[derive(Clone)]
pub struct PreparedDns {
    config: Option<ResolverConfig>,
    options: ResolverOpts,
    os_fallback: bool,
    #[cfg(test)]
    sockets: Arc<std::sync::atomic::AtomicUsize>,
}
impl PreparedDns {
    /// Read synchronous system configuration without opening sockets or spawning a runtime.
    pub fn system() -> Result<Self, DnsError> {
        match hickory_resolver::system_conf::read_system_conf()
            .ok()
            .and_then(|(config, options)| Self::new(config, options).ok())
        {
            Some(mut prepared) => {
                prepared.os_fallback = true;
                Ok(prepared)
            }
            None => Ok(Self {
                config: None,
                options: ResolverOpts::default(),
                os_fallback: true,
                #[cfg(test)]
                sockets: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            }),
        }
    }
    /// Restrict system or private-test nameservers before the resolver can create background work.
    fn new(config: ResolverConfig, mut options: ResolverOpts) -> Result<Self, DnsError> {
        let (_, _, servers) = config.into_parts();
        if servers.is_empty()
            || servers.len() > 32
            || servers.iter().any(|s| {
                s.connections.is_empty()
                    || s.connections.len() > 2
                    || s.connections
                        .iter()
                        .any(|c| !matches!(c.protocol, ProtocolConfig::Udp | ProtocolConfig::Tcp))
            })
        {
            return Err(DnsError::InvalidConfig);
        }
        options.use_hosts_file = ResolveHosts::Never;
        options.cache_size = 0;
        options.attempts = 1;
        options.ip_strategy = LookupIpStrategy::Ipv4AndIpv6;
        options.max_active_requests = 2;
        options.num_concurrent_reqs = 2;
        Ok(Self {
            config: Some(ResolverConfig::from_name_servers(servers)),
            options,
            os_fallback: false,
            #[cfg(test)]
            sockets: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        })
    }
    /// Resolve an absolute name with a fresh bounded scope; system lookups fall back to OS getaddrinfo
    /// so Windows hosts entries, VPN split-DNS, and multi-adapter configurations work reliably.
    pub async fn resolve(&self, host: &str, deadline: Instant) -> Result<Vec<IpAddr>, DnsError> {
        if !valid_ascii_dns_name(host) {
            return Err(DnsError::InvalidConfig);
        }
        if Instant::now() >= deadline {
            return Err(DnsError::Timeout);
        }
        let hickory_result = if let Some(config) = &self.config {
            let scope = LookupScope::new();
            let runtime = ScopedRuntime {
                inner: TokioRuntimeProvider::default(),
                handle: scope.handle.clone(),
                #[cfg(test)]
                sockets: self.sockets.clone(),
            };
            let resolver = Resolver::builder_with_config(config.clone(), runtime)
                .with_options(self.options.clone())
                .build()
                .map_err(|_| DnsError::Resolve)?;
            let name = if host.ends_with('.') {
                host.to_owned()
            } else {
                format!("{host}.")
            };
            let result = tokio::time::timeout_at(deadline, async {
                tokio::select! {
                    _ = scope.handle.exceeded() => Err(DnsError::Limit),
                    lookup = resolver.lookup_ip(name) => {
                        let lookup = lookup.map_err(|_| DnsError::Resolve)?;
                        if scope.handle.limited() {
                            return Err(DnsError::Limit);
                        }
                        let mut addresses = Vec::new();
                        addresses.try_reserve_exact(32).map_err(|_| DnsError::Allocation)?;
                        for ip in lookup.iter().take(33) {
                            if addresses.len() == 32 {
                                return Err(DnsError::Limit);
                            }
                            addresses.push(ip);
                        }
                        if addresses.is_empty() {
                            return Err(DnsError::Resolve);
                        }
                        Ok(addresses)
                    }
                }
            })
            .await
            .map_err(|_| DnsError::Timeout)
            .flatten()
            .and_then(|addresses| {
                if Instant::now() >= deadline {
                    Err(DnsError::Timeout)
                } else {
                    Ok(addresses)
                }
            });
            drop(resolver);
            scope.finish(result)
        } else {
            Err(DnsError::Resolve)
        };

        if hickory_result.is_ok() || !self.os_fallback || Instant::now() >= deadline {
            return hickory_result;
        }
        resolve_via_os(host, deadline).await
    }
}

async fn resolve_via_os(host: &str, deadline: Instant) -> Result<Vec<IpAddr>, DnsError> {
    let target = host.strip_suffix('.').unwrap_or(host);
    let lookup = tokio::time::timeout_at(deadline, tokio::net::lookup_host((target, 0)))
        .await
        .map_err(|_| DnsError::Timeout)?
        .map_err(|_| DnsError::Resolve)?;
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for addr in lookup {
        if v4.len() + v6.len() >= 32 {
            break;
        }
        let ip = addr.ip();
        let list = if ip.is_ipv4() { &mut v4 } else { &mut v6 };
        if !list.contains(&ip) {
            list.push(ip);
        }
    }
    v4.extend(v6);
    if v4.is_empty() {
        return Err(DnsError::Resolve);
    }
    Ok(v4)
}
/// Validate an ASCII DNS name before it can become resolver work or a TLS identity.
pub fn valid_ascii_dns_name(value: &str) -> bool {
    if value.is_empty() || value.len() > 253 || !value.is_ascii() {
        return false;
    }
    let dns = value.strip_suffix('.').unwrap_or(value);
    dns.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.as_bytes()[0].is_ascii_alphanumeric()
            && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Resolver failures keep no question, answer, name server address or dependency error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsError {
    InvalidConfig,
    Resolve,
    Limit,
    Allocation,
    Timeout,
}

struct State {
    tasks: JoinSet<()>,
    closed: bool,
    limit: bool,
}
#[derive(Clone)]
struct Handle {
    state: Arc<Mutex<State>>,
    wake: Arc<Notify>,
}
impl Handle {
    /// Observe the permanent admission failure of this lookup, never an arbitrary dependency error string.
    fn limited(&self) -> bool {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).limit
    }
    /// A stored Notify permit prevents a spawn-limit event from being lost before select starts polling.
    async fn exceeded(&self) {
        loop {
            if self.limited() {
                return;
            }
            self.wake.notified().await;
        }
    }
}
impl Spawn for Handle {
    fn spawn_bg(&mut self, future: impl Future<Output = ()> + Send + 'static) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        while state.tasks.try_join_next().is_some() {}
        if state.closed {
            return;
        }
        if state.tasks.len() >= 8 {
            state.limit = true;
            self.wake.notify_one();
            return;
        }
        state.tasks.spawn(future);
    }
}
struct LookupScope {
    handle: Handle,
}
impl LookupScope {
    /// A lookup creates its own task set in the caller's currently running Tokio context.
    fn new() -> Self {
        Self {
            handle: Handle {
                state: Arc::new(Mutex::new(State {
                    tasks: JoinSet::new(),
                    closed: false,
                    limit: false,
                })),
                wake: Arc::new(Notify::new()),
            },
        }
    }
}
impl LookupScope {
    /// Closing and reading the sticky limit under one lock prevents a coincident resolver error from hiding admission failure.
    fn finish<T>(self, result: Result<T, DnsError>) -> Result<T, DnsError> {
        if self.close() {
            Err(DnsError::Limit)
        } else {
            result
        }
    }
    /// Linearize final admission before exposing an outcome; cancellation uses the same idempotent cleanup.
    fn close(&self) -> bool {
        let mut state = self.handle.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        state.tasks.abort_all();
        state.limit
    }
}
impl Drop for LookupScope {
    fn drop(&mut self) {
        self.close();
    }
}
#[derive(Clone)]
struct ScopedRuntime {
    inner: TokioRuntimeProvider,
    handle: Handle,
    #[cfg(test)]
    sockets: Arc<std::sync::atomic::AtomicUsize>,
}
/// Socket ownership follows the dependency's real UDP object; tests count its lifetime, not bind requests.
struct ScopedUdp {
    inner: <TokioRuntimeProvider as RuntimeProvider>::Udp,
    #[cfg(test)]
    sockets: Arc<std::sync::atomic::AtomicUsize>,
}
impl DnsUdpSocket for ScopedUdp {
    type Time = <<TokioRuntimeProvider as RuntimeProvider>::Udp as DnsUdpSocket>::Time;
    fn poll_recv_from(
        &self,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<(usize, SocketAddr)>> {
        DnsUdpSocket::poll_recv_from(&self.inner, cx, buf)
    }
    fn poll_send_to(
        &self,
        cx: &mut Context<'_>,
        buf: &[u8],
        target: SocketAddr,
    ) -> Poll<io::Result<usize>> {
        DnsUdpSocket::poll_send_to(&self.inner, cx, buf, target)
    }
}
impl Drop for ScopedUdp {
    fn drop(&mut self) {
        #[cfg(test)]
        self.sockets
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
impl RuntimeProvider for ScopedRuntime {
    type Handle = Handle;
    type Timer = <TokioRuntimeProvider as RuntimeProvider>::Timer;
    type Udp = ScopedUdp;
    type Tcp = <TokioRuntimeProvider as RuntimeProvider>::Tcp;
    fn create_handle(&self) -> Self::Handle {
        self.handle.clone()
    }
    fn connect_tcp(
        &self,
        server_addr: SocketAddr,
        bind_addr: Option<SocketAddr>,
        timeout: Option<Duration>,
    ) -> Pin<Box<dyn Send + Future<Output = io::Result<Self::Tcp>>>> {
        self.inner.connect_tcp(server_addr, bind_addr, timeout)
    }
    fn bind_udp(
        &self,
        local_addr: SocketAddr,
        server_addr: SocketAddr,
    ) -> Pin<Box<dyn Send + Future<Output = io::Result<Self::Udp>>>> {
        let future = self.inner.bind_udp(local_addr, server_addr);
        #[cfg(test)]
        let sockets = self.sockets.clone();
        Box::pin(async move {
            let inner = future.await?;
            #[cfg(test)]
            sockets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(ScopedUdp {
                inner,
                #[cfg(test)]
                sockets,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Count a live background future through actual Drop, not merely an abort request.
    struct Live(Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Live {
        fn drop(&mut self) {
            self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    #[tokio::test]
    async fn scope_enforces_spawn_limit_and_aborts_its_actual_background_work() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let scope = LookupScope::new();
        let mut handle = scope.handle.clone();
        let count = Arc::new(AtomicUsize::new(0));
        for _ in 0..8 {
            let live = Live(count.clone());
            count.fetch_add(1, Ordering::SeqCst);
            handle.spawn_bg(async move {
                let _live = live;
                std::future::pending::<()>().await;
            });
        }
        handle.spawn_bg(std::future::pending());
        assert!(handle.limited());
        tokio::time::timeout(Duration::from_secs(1), handle.exceeded())
            .await
            .unwrap();
        let outcome = scope.finish(Err::<(), _>(DnsError::Resolve)).unwrap_err();
        assert_eq!(outcome, DnsError::Limit);
        tokio::time::timeout(Duration::from_secs(1), async {
            while count.load(Ordering::SeqCst) != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        handle.spawn_bg(async { panic!("closed scope spawned work") });
        assert!(handle.state.lock().unwrap().closed);
    }
    /// Preserve the query question and transaction ID while supplying one independent loopback address record.
    fn answer(query: &[u8]) -> Vec<u8> {
        assert!(query.len() >= 17);
        let mut at = 12;
        while query[at] != 0 {
            at += usize::from(query[at]) + 1;
        }
        at += 1;
        let kind = u16::from_be_bytes([query[at], query[at + 1]]);
        let end = at + 4;
        let mut reply = query[..end].to_vec();
        reply[2..4].copy_from_slice(&[0x81, 0x80]);
        reply[4..6].copy_from_slice(&[0, 1]);
        reply[6..8].copy_from_slice(&[0, 1]);
        reply[8..12].fill(0);
        reply.extend_from_slice(&[0xc0, 0x0c]);
        reply.extend_from_slice(&kind.to_be_bytes());
        reply.extend_from_slice(&[0, 1, 0, 0, 0, 1]);
        match kind {
            1 => reply.extend_from_slice(&[0, 4, 127, 0, 0, 1]),
            28 => {
                reply.extend_from_slice(&[0, 16]);
                reply.extend_from_slice(&std::net::Ipv6Addr::LOCALHOST.octets());
            }
            _ => panic!("unexpected question kind"),
        }
        reply
    }
    /// Restrict test resolver traffic to a private loopback endpoint without adding a public resolver override.
    fn prepared(port: u16, tcp: bool) -> PreparedDns {
        let mut server = if tcp {
            hickory_resolver::config::NameServerConfig::tcp(std::net::Ipv4Addr::LOCALHOST.into())
        } else {
            hickory_resolver::config::NameServerConfig::udp(std::net::Ipv4Addr::LOCALHOST.into())
        };
        server.connections[0].port = port;
        PreparedDns::new(
            ResolverConfig::from_name_servers(vec![server]),
            ResolverOpts::default(),
        )
        .unwrap()
    }
    /// Observe actual UDP object Drop after success or cancellation; yielding alone is not the assertion.
    async fn sockets_released(prepared: &PreparedDns) {
        use std::sync::atomic::Ordering;
        tokio::time::timeout(Duration::from_secs(2), async {
            while prepared.sockets.load(Ordering::SeqCst) != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn absolute_udp_lookup_and_cancel_release_actual_scoped_sockets() {
        for mode in 0..3 {
            let cancel = mode != 0;
            let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let resolver = prepared(server.local_addr().unwrap().port(), false);
            let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
            let peer = tokio::spawn(async move {
                let mut seen = Some(seen_tx);
                loop {
                    let mut bytes = [0; 1024];
                    let (len, from) = server.recv_from(&mut bytes).await.unwrap();
                    // No environment search suffix may be appended to the requested name.
                    assert!(bytes[12..len].starts_with(b"\x07example\x04test\0"));
                    if let Some(tx) = seen.take() {
                        tx.send(()).unwrap();
                    }
                    if !cancel {
                        server.send_to(&answer(&bytes[..len]), from).await.unwrap();
                    }
                }
            });
            let mut lookup = Box::pin(resolver.resolve(
                "example.test",
                Instant::now()
                    + if mode == 2 {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_secs(2)
                    },
            ));
            if cancel {
                tokio::select! { _=seen_rx=>{}, result=&mut lookup=>panic!("lookup completed before cancellation: {}",result.is_ok()) }
                assert!(resolver.sockets.load(std::sync::atomic::Ordering::SeqCst) > 0);
                if mode == 1 {
                    drop(lookup);
                } else {
                    let error = lookup.await.unwrap_err();
                    assert_eq!(error, DnsError::Timeout);
                }
            } else {
                let result = lookup.await.unwrap();
                assert!(result.contains(&IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)));
                assert!(result.contains(&IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)));
            }
            sockets_released(&resolver).await;
            peer.abort();
            let _ = peer.await;
        }
    }
    #[tokio::test]
    async fn absolute_tcp_lookup_and_cancel_close_peer_connections() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for mode in 0..3 {
            let cancel = mode != 0;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let resolver = prepared(listener.local_addr().unwrap().port(), true);
            let active = Arc::new(AtomicUsize::new(0));
            let accepted = Arc::new(AtomicUsize::new(0));
            let eof = Arc::new(AtomicUsize::new(0));
            let (seen_tx, mut seen_rx) = tokio::sync::mpsc::channel(4);
            let active_peer = active.clone();
            let accepted_peer = accepted.clone();
            let eof_peer = eof.clone();
            let peer = tokio::spawn(async move {
                let mut tasks = JoinSet::new();
                loop {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    active_peer.fetch_add(1, Ordering::SeqCst);
                    accepted_peer.fetch_add(1, Ordering::SeqCst);
                    let active = active_peer.clone();
                    let eof = eof_peer.clone();
                    let seen = seen_tx.clone();
                    tasks.spawn(async move {
                        loop {
                            let mut length = [0; 2];
                            if stream.read_exact(&mut length).await.is_err() {
                                eof.fetch_add(1, Ordering::SeqCst);
                                break;
                            }
                            let len = usize::from(u16::from_be_bytes(length));
                            assert!(len <= 1024);
                            let mut bytes = vec![0; len];
                            stream.read_exact(&mut bytes).await.unwrap();
                            assert!(bytes[12..].starts_with(b"\x07example\x04test\0"));
                            seen.send(()).await.unwrap();
                            if !cancel {
                                let reply = answer(&bytes);
                                stream
                                    .write_all(&(reply.len() as u16).to_be_bytes())
                                    .await
                                    .unwrap();
                                stream.write_all(&reply).await.unwrap();
                            }
                        }
                        active.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            });
            let mut lookup = Box::pin(resolver.resolve(
                "example.test",
                Instant::now()
                    + if mode == 2 {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_secs(2)
                    },
            ));
            if cancel {
                tokio::select! { _=seen_rx.recv()=>{}, result=&mut lookup=>panic!("lookup completed before cancellation: {}",result.is_ok()) }
                if mode == 1 {
                    drop(lookup);
                } else {
                    let error = lookup.await.unwrap_err();
                    assert_eq!(error, DnsError::Timeout);
                }
            } else {
                assert!(!lookup.await.unwrap().is_empty());
            }
            tokio::time::timeout(Duration::from_secs(2), async {
                while active.load(Ordering::SeqCst) != 0 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert!(accepted.load(Ordering::SeqCst) > 0);
            assert_eq!(accepted.load(Ordering::SeqCst), eof.load(Ordering::SeqCst));
            peer.abort();
            let _ = peer.await;
        }
    }
}
