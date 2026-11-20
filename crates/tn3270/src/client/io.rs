use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::{self, Instant},
};
use zeroize::Zeroizing;

use crate::{
    session::{Session, SessionEvent},
    telnet::WireBytes,
};

use super::{
    ClientError, ClientFailure, Connection, Failure, Phase,
    config::{Socket, before},
};

const READ_BLOCK: usize = 8192;

impl Connection {
    /// Wait for a published event or the supplied read deadline. A quiet read
    /// timeout keeps an idle connection live. During a write its delivery is uncertain.
    pub async fn poll(&mut self, deadline: Instant) -> Result<Vec<SessionEvent>, ClientFailure> {
        self.require_open(Phase::Read).map_err(ClientFailure::new)?;
        if !self.startup.is_empty() {
            return Ok(std::mem::take(&mut self.startup));
        }
        loop {
            let events = self.read_chunk(deadline, Phase::Read).await?;
            if !events.is_empty() {
                return Ok(events);
            }
        }
    }

    pub(super) async fn read_chunk(
        &mut self,
        deadline: Instant,
        phase: Phase,
    ) -> Result<Vec<SessionEvent>, ClientFailure> {
        let key_end = self.session.pending_key_deadline().map(Instant::from_std);
        let wake = key_end.map_or(deadline, |end| deadline.min(end));
        let socket = self.socket.as_mut().ok_or_else(|| {
            ClientFailure::new(
                self.end
                    .unwrap_or_else(|| ClientError::local(phase, Failure::Closed)),
            )
        })?;
        let mut bytes = Zeroizing::new([0; READ_BLOCK]);
        let received = tokio::select! {
            biased;
            () = time::sleep_until(wake) => {
                if key_end.is_some_and(|end| end <= deadline)
                    && let Some(event) = self.session.poll_deadline(Instant::now().into_std())
                {
                    return Ok(vec![event]);
                }
                return Err(ClientFailure::new(ClientError::local(phase, Failure::Timeout)));
            }
            result = socket.read(&mut bytes[..]) => result,
        };
        let n = match received {
            Ok(0) => {
                let failure = self
                    .session
                    .finish()
                    .err()
                    .map_or(Failure::Eof, Failure::Session);
                let error = ClientError::local(phase, failure);
                self.retire(error);
                return Err(ClientFailure::new(error));
            }
            Ok(n) => n,
            Err(_) => {
                let error = ClientError::local(phase, Failure::Io);
                self.retire(error);
                return Err(ClientFailure::new(error));
            }
        };

        let mut published = Vec::new();
        let (events, protocol_error) =
            match self.session.receive(&bytes[..n], Instant::now().into_std()) {
                Ok(events) => (events, None),
                Err(failure) => (failure.events, Some(failure.error)),
            };
        for event in events {
            match event {
                SessionEvent::Send(data) => {
                    if let Err(error) = self.flush(data, deadline).await {
                        return Err(ClientFailure {
                            error,
                            events: published,
                        });
                    }
                }
                SessionEvent::DeferredFunction {
                    data,
                    function,
                    expires_at,
                } => {
                    let key_deadline = Instant::from_std(expires_at);
                    if let Err(error) = self.flush(data, deadline.min(key_deadline)).await {
                        if key_deadline <= deadline
                            && error.failure == Failure::Timeout
                            && error.delivery == super::Delivery::NotSent
                        {
                            published.push(SessionEvent::FunctionKeyExpired(function));
                        }
                        return Err(ClientFailure {
                            error,
                            events: published,
                        });
                    }
                }
                visible => published.push(visible),
            }
        }
        if let Some(protocol_error) = protocol_error {
            let error = ClientError::local(phase, Failure::Session(protocol_error));
            self.retire(error);
            return Err(ClientFailure {
                error,
                events: published,
            });
        }
        Ok(published)
    }

    pub(super) async fn flush(
        &mut self,
        bytes: WireBytes,
        deadline: Instant,
    ) -> Result<(), ClientError> {
        if Instant::now() >= deadline {
            let error = ClientError::local(Phase::Write, Failure::Timeout);
            self.retire(error);
            return Err(error);
        }
        let socket = self.socket.take().ok_or_else(|| {
            self.end
                .unwrap_or_else(|| ClientError::local(Phase::Write, Failure::Closed))
        })?;
        // The polled future owns the socket. Dropping it after write may
        // abandon partial TLS/TCP output, so no later call can reuse the socket.
        self.end = Some(ClientError::writing(Failure::Cancelled));
        let mut owner = Writing {
            socket: Some(socket),
            session: &mut self.session,
        };
        let mut attempted = false;
        let socket = owner.socket.as_mut().expect("write owns one socket");
        let result = async {
            let mut remaining = bytes.expose();
            while !remaining.is_empty() {
                let written = before(deadline, Phase::Write, async {
                    attempted = true;
                    socket
                        .write(remaining)
                        .await
                        .map_err(|_| ClientError::writing(Failure::Io))
                })
                .await?;
                if written == 0 {
                    return Err(ClientError::writing(Failure::Io));
                }
                remaining = &remaining[written..];
            }
            before(deadline, Phase::Write, async {
                socket
                    .flush()
                    .await
                    .map_err(|_| ClientError::writing(Failure::Io))
            })
            .await
        }
        .await;
        if let Err(error) = result {
            drop(owner);
            let error = if attempted {
                ClientError::writing(error.failure)
            } else {
                error
            };
            self.retire(error);
            return Err(error);
        }
        self.socket = owner.socket.take();
        self.end = None;
        Ok(())
    }

    /// Retire locally before attempting stream shutdown. A caller can abandon
    /// waiting for shutdown without keeping the connection usable.
    pub async fn close(&mut self, deadline: Instant) -> Result<(), ClientError> {
        self.startup.clear();
        let Some(mut socket) = self.socket.take() else {
            self.session.close();
            return Ok(());
        };
        self.retire(ClientError::local(Phase::Close, Failure::Closed));
        let result = before(deadline, Phase::Close, async {
            socket
                .shutdown()
                .await
                .map_err(|_| ClientError::local(Phase::Close, Failure::Io))
        })
        .await;
        if let Err(error) = result {
            self.end = Some(error);
        }
        result
    }
}

struct Writing<'a> {
    socket: Option<Socket>,
    session: &'a mut Session,
}

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        if self.socket.is_some() {
            self.session.close();
        }
    }
}
