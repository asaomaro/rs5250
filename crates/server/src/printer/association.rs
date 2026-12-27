//! A display owns a counted use of an existing printer entry, including while it starts.
use super::{DeviceState, Entry, Error, Prepared, Registry};
use crate::{
    authority::{Authority, Principal},
    settings::AssociatedDeviceName,
};
use std::sync::Arc;
use ts5250_tn5250::printer::client::{PrinterState, PrinterUpdates};

pub(crate) struct AssociatedUse {
    entry: Option<Arc<Entry>>,
}

impl Registry {
    pub(crate) fn attach(
        self: &Arc<Self>,
        authority: Authority,
        creator: Principal,
        prepared: Prepared,
    ) -> Result<AssociatedUse, Error> {
        let mut book = self.book.lock().map_err(|_| Error::Unavailable)?;
        book.prune();
        if book.closed {
            return Err(Error::Unavailable);
        }
        let _admitted = authority.admit(&creator, None)?;
        let mut blocked = false;
        // Several independent sessions can have the same key. A confirmed device
        // can start now even when a different session is still negotiating.
        for allow_starting in [false, true] {
            for entry in book.entries.values() {
                if entry.creator() != creator.grant() || entry.target != prepared.target {
                    continue;
                }
                let mut state = entry.state.lock().map_err(|_| Error::Unavailable)?;
                if state.finished_at.is_some() {
                    continue;
                }
                blocked = true;
                let eligible = match *entry.device.borrow() {
                    DeviceState::Ready { ref native, .. } => native_live(native),
                    DeviceState::Starting => allow_starting,
                    DeviceState::Unavailable => false,
                };
                if state.closing || !*entry.claimed.borrow() || !eligible {
                    continue;
                }
                state.display_uses = state
                    .display_uses
                    .checked_add(1)
                    .ok_or(Error::Unavailable)?;
                return Ok(AssociatedUse {
                    entry: Some(entry.clone()),
                });
            }
        }
        if blocked {
            return Err(Error::Busy);
        }
        let entry = self.allocate(&mut book, authority, creator, prepared, true)?;
        Ok(AssociatedUse { entry: Some(entry) })
    }
}

impl AssociatedUse {
    pub(crate) fn weak_entry(&self) -> std::sync::Weak<Entry> {
        self.entry.as_ref().map(Arc::downgrade).unwrap_or_default()
    }
    pub(crate) async fn device(&self) -> Result<AssociatedDeviceName, Error> {
        let entry = self.entry.as_ref().ok_or(Error::Missing)?;
        let mut updates = entry.device.subscribe();
        let device = updates
            .wait_for(|state| !matches!(state, DeviceState::Starting))
            .await
            .map_err(|_| Error::Unavailable)?
            .clone();
        let state = entry.state.lock().map_err(|_| Error::Unavailable)?;
        if state.closing || state.finished_at.is_some() {
            return Err(Error::Unavailable);
        }
        match device {
            DeviceState::Ready { name, native } if native_live(&native) => Ok(name),
            _ => Err(Error::Unavailable),
        }
    }

    pub(crate) async fn close(mut self) {
        if let Some(entry) = self.release() {
            entry.wait_closed().await;
        }
    }

    /// Wait until startup can no longer depend on this printing connection.
    pub(crate) async fn lost(&self) {
        if let Some(entry) = &self.entry {
            let mut device = entry.device.subscribe();
            let DeviceState::Ready { native, .. } = device.borrow().clone() else {
                return;
            };
            tokio::select! {
                _ = device.wait_for(|state| matches!(state, DeviceState::Unavailable)) => {}
                _ = wait_native_loss(native) => {}
            }
        }
    }

    /// Once the initial display is available, order establishment against printer retirement.
    pub(crate) fn can_establish_display(&self) -> bool {
        let Some(entry) = &self.entry else {
            return false;
        };
        entry.state.lock().is_ok_and(|state| {
            !state.closing && matches!(*entry.device.borrow(), DeviceState::Ready { ref native, .. } if native_live(native))
        })
    }

    fn release(&mut self) -> Option<Arc<Entry>> {
        let entry = self.entry.take()?;
        {
            let mut state = entry.state.lock().ok()?;
            state.display_uses -= 1;
            if !entry.managed || state.display_uses != 0 {
                return None;
            }
            // The last release and a concurrent new borrower see one ordering.
            entry.begin_close(&mut state, false);
        }
        Some(entry)
    }
}

impl Entry {
    /// Publish only the identity of a live, confirmed printer already owned by the display.
    pub(crate) fn publish_associated<T>(
        &self,
        handoff: impl FnOnce(&str, &crate::settings::Label) -> (T, bool),
    ) -> Option<T> {
        let mut state = self.state.lock().ok()?;
        if state.closing || state.hidden || !*self.claimed.borrow() || !self.native_ready() {
            return None;
        }
        let (reply, published) = handoff(self.handle(), &self.label);
        // Internal acquisition keeps the connection alive. Only the authorized display can publish it.
        state.published_association |= published;
        Some(reply)
    }

    fn native_ready(&self) -> bool {
        matches!(*self.device.borrow(), DeviceState::Ready { ref native, .. } if native_live(native))
    }
}
fn native_live(native: &PrinterUpdates) -> bool {
    !matches!(native.latest(), PrinterState::Closed(_))
}

async fn wait_native_loss(mut native: PrinterUpdates) {
    while native_live(&native) && native.changed().await.is_some() {}
}

impl Drop for AssociatedUse {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Identifier, Label, Scope};
    use std::{num::NonZeroU16, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time::timeout,
    };
    use ts5250_tn5250::{
        printer::{client::PrinterOutputPolicy, connection::PrinterOptions, core::PrinterReply},
        protocol::gds::{RecordOptions, build_record},
        session::transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    };

    #[test]
    fn native_eof_fences_startup_while_the_report_renderer_waits() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap()
            .block_on(async {
                let limit = Duration::from_secs(1);
                let (release, occupied) = std::sync::mpsc::channel();
                let blocker = tokio::task::spawn_blocking(move || occupied.recv());
                let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
                let transport = TransportConfig::prepare(
                    "127.0.0.1",
                    NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap(),
                    TransportSecurity::Plaintext,
                    ConnectTimeouts::default(),
                )
                .unwrap();
                let registry = Arc::new(Registry::default());
                let authority = Authority::local().unwrap();
                let principal = authority.local_principal().unwrap();
                let lease = registry
                    .attach(
                        authority.clone(),
                        principal.clone(),
                        Prepared {
                            label: Label::new("synthetic printer").ok().unwrap(),
                            target: super::super::Target {
                                scope: Scope::Shared,
                                revision: 0,
                                session: Identifier::new("printer").ok().unwrap(),
                            },
                            plan: (
                                transport,
                                PrinterOptions::new(37),
                                PrinterOutputPolicy::Capture,
                            ),
                            auto_pdf_directory: None,
                            pdf_options: Default::default(),
                            auto_print_printer: None,
                        },
                    )
                    .ok()
                    .unwrap();
                let (mut peer, _) = timeout(limit, listener.accept()).await.unwrap().unwrap();
                peer.write_all(&[255, 253, 0, 255, 251, 0]).await.unwrap();
                let mut greeting = [0; 6];
                timeout(limit, peer.read_exact(&mut greeting))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(greeting, [255, 251, 0, 255, 253, 0]);

                let mut status = [0x40; 62];
                status[6..10].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
                status[18..22].copy_from_slice(&[0xd7, 0xd9, 0xe3, 0xf1]);
                let mut startup = build_record(0, &status, RecordOptions::default()).unwrap();
                startup[4] = 0x90;
                startup.extend_from_slice(&[255, 239]);
                peer.write_all(&startup).await.unwrap();
                let name = timeout(limit, lease.device()).await.unwrap().ok().unwrap();
                assert_eq!(name.as_str(), "PRT1");
                assert!(lease.can_establish_display());
                let handle = lease.entry.as_ref().unwrap().handle();
                assert!(matches!(
                    registry.find(&authority, &principal, handle),
                    Err(Error::Missing)
                ));

                let data = build_record(1, &[0xc1], RecordOptions::default()).unwrap();
                let mut end = build_record(1, &[], RecordOptions::default()).unwrap();
                end[7] = 8;
                peer.write_all(
                    &[data.as_slice(), &[255, 239], end.as_slice(), &[255, 239]].concat(),
                )
                .await
                .unwrap();
                let expected = [PrinterReply::NoError.record().as_slice(), &[255, 239]].concat();
                let mut replies = vec![0; expected.len() * 2];
                timeout(limit, peer.read_exact(&mut replies))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(replies, expected.repeat(2));
                timeout(limit, async {
                    while registry.rendering.available_permits() == 2 {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();

                drop(peer);
                timeout(limit, lease.lost()).await.unwrap();
                let entry = lease.entry.as_ref().unwrap();
                assert!(matches!(*entry.device.borrow(), DeviceState::Ready { .. }));
                assert!(!lease.can_establish_display());
                release.send(()).unwrap();
                blocker.await.unwrap().unwrap();
                lease.close().await;
            });
    }
}
