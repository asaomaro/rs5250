use std::{mem::size_of, time::Instant};

use crate::{
    datastream::{Aid, HostEvent, apply_host_record},
    screen::{Cell, Field},
    telnet::Event,
};

use super::{ReceiveFailure, Session, SessionError, SessionEvent};

const MAX_RECEIVE_BYTES: usize = 64 * 1024;
const MAX_EVENTS: usize = 512;
const MAX_EVENT_BYTES: usize = 2 * 1024 * 1024;

impl Session {
    /// Return events for confirmed records, including the prefix of a socket
    /// read whose later record fails. The failed record emits no events.
    pub fn receive(
        &mut self,
        input: &[u8],
        now: Instant,
    ) -> Result<Vec<SessionEvent>, ReceiveFailure> {
        self.engine().map_err(|error| ReceiveFailure {
            error,
            events: Vec::new(),
        })?;
        let mut events = EventBuffer::default();
        if let Err(error) = self.receive_inner(input, now, &mut events) {
            self.retire();
            return Err(ReceiveFailure {
                error,
                events: events.items,
            });
        }
        Ok(events.items)
    }

    fn receive_inner(
        &mut self,
        input: &[u8],
        now: Instant,
        events: &mut EventBuffer,
    ) -> Result<(), SessionError> {
        if input.len() > MAX_RECEIVE_BYTES {
            return Err(SessionError::WorkLimit);
        }
        if let Some(expired) = self.poll_deadline(now) {
            events.push(expired, 0)?;
        }
        for &byte in input {
            let event = self
                .engine
                .as_mut()
                .ok_or(SessionError::Closed)?
                .push(byte)
                .map_err(SessionError::Telnet)?;
            if let Some(event) = event {
                let checkpoint = (events.items.len(), events.bytes);
                if let Err(error) = self.accept_event(event, events) {
                    events.items.truncate(checkpoint.0);
                    events.bytes = checkpoint.1;
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn accept_event(&mut self, event: Event, events: &mut EventBuffer) -> Result<(), SessionError> {
        match event {
            Event::Send(data) => {
                let len = data.retained_bytes();
                events.push(SessionEvent::Send(data), len)?;
            }
            Event::Display { bytes, reset } => {
                if reset {
                    self.transition(events)?;
                }
                let effects =
                    apply_host_record(&mut self.screen, bytes.expose(), self.extended_stream)
                        .map_err(SessionError::Record)?;
                for effect in effects {
                    match effect {
                        HostEvent::Send(data) => {
                            let frame = self
                                .engine()?
                                .encode_display(data.expose())
                                .map_err(SessionError::Telnet)?;
                            let len = frame.retained_bytes();
                            events.push(SessionEvent::Send(frame), len)?;
                        }
                        HostEvent::KeyboardRestored => self.editor.insert = false,
                        HostEvent::Alarm => events.push(SessionEvent::Alarm, 0)?,
                    }
                }
                if !self.screen.keyboard_locked()
                    && let Some(pending) = self.pending.take()
                {
                    let data = self.queue_aid(Aid::Pf(pending.function))?;
                    let len = data.retained_bytes();
                    events.push(
                        SessionEvent::DeferredFunction {
                            data,
                            function: pending.function,
                            expires_at: pending.expires_at,
                        },
                        len,
                    )?;
                }
                self.changed();
                self.push_view(events)?;
            }
            Event::Nvt { bytes, reset } => {
                if reset {
                    self.transition(events)?;
                    self.changed();
                    self.push_view(events)?;
                }
                let len = bytes.retained_bytes();
                events.push(SessionEvent::Nvt { data: bytes, reset }, len)?;
            }
            Event::Greeting(byte) => events.push(SessionEvent::Greeting(byte), 1)?,
        }
        Ok(())
    }

    fn transition(&mut self, events: &mut EventBuffer) -> Result<(), SessionError> {
        self.reset_display();
        if let Some(pending) = self.pending.take() {
            events.push(SessionEvent::FunctionKeyInterrupted(pending.function), 0)?;
        }
        Ok(())
    }

    fn push_view(&self, events: &mut EventBuffer) -> Result<(), SessionError> {
        events.check(
            usize::from(self.screen.dimensions().cells())
                * (size_of::<Cell>() + size_of::<Field>()),
        )?;
        events.items.push(SessionEvent::Screen(self.view()));
        Ok(())
    }
}

#[derive(Default)]
struct EventBuffer {
    items: Vec<SessionEvent>,
    bytes: usize,
}

impl EventBuffer {
    fn check(&mut self, bytes: usize) -> Result<(), SessionError> {
        if self.items.len() == MAX_EVENTS || bytes > MAX_EVENT_BYTES - self.bytes {
            return Err(SessionError::WorkLimit);
        }
        self.bytes += bytes;
        Ok(())
    }

    fn push(&mut self, event: SessionEvent, bytes: usize) -> Result<(), SessionError> {
        self.check(bytes)?;
        self.items.push(event);
        Ok(())
    }
}
