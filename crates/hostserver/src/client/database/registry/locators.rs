//! Locator lookups check the live statement/result chain before lending wire context.
//! Parent lifetimes and the known/unknown cleanup boundary come from Database research F30/F31/F33.
use super::{Key, RegistryOperation, RemoteState, Resources, Slots, Token};
use crate::{
    client::database::{InputLobToken, OutputLobToken},
    database::{
        error::{DatabaseErrorKind as Kind, Result},
        format::{DescriptorRole, LocatorKind},
        limits::{OperationWork, Resource, RetentionLease},
        lob::LobTarget,
        request::{StatementTarget, WireHandle},
    },
};
use zeroize::Zeroizing;

/// Only adapters for validated marker and result-row metadata create this private input.
pub(in crate::client::database) struct LocatorValue {
    pub(in crate::client::database) handle: Zeroizing<i32>,
    pub(in crate::client::database) kind: LocatorKind,
    pub(in crate::client::database) ccsid: u16,
    pub(in crate::client::database) maximum: Option<i32>,
}

#[derive(Clone, Copy)]
enum Origin {
    Input { marker: usize },
    Output { result: Key, column: usize },
}

pub(super) struct Locator {
    statement: Key,
    rpb: u16,
    origin: Origin,
    value: LocatorValue,
    state: RemoteState,
    _lease: RetentionLease,
}

/// Common mechanics can borrow either capability without making them interchangeable.
#[derive(Clone, Copy)]
pub(in crate::client::database) enum LocatorTokenRef<'a> {
    Input(&'a InputLobToken),
    Output(&'a OutputLobToken),
}

impl<'a> LocatorTokenRef<'a> {
    fn token(self) -> &'a Token {
        match self {
            Self::Input(token) => &token.inner,
            Self::Output(token) => &token.inner,
        }
    }
}

pub(in crate::client::database) struct LocatorContext<'a> {
    pub(in crate::client::database) target: LobTarget<'a>,
    pub(in crate::client::database) kind: LocatorKind,
    pub(in crate::client::database) ccsid: u16,
    pub(in crate::client::database) maximum: Option<i32>,
}

impl Resources {
    /// Register a host-supplied input locator under a live statement and its marker.
    pub(in crate::client::database) fn register_input_locator(
        &mut self,
        statement: &super::StatementToken,
        marker: usize,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<InputLobToken> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let statement = self.key(&statement.inner)?;
        operation.work.limits().check(
            Resource::Markers,
            marker.checked_add(1).ok_or(Kind::Overflow)?,
        )?;
        let inner = self.register_locator(statement, Origin::Input { marker }, value, operation)?;
        Ok(InputLobToken { inner })
    }

    /// Register an output only on the owning result and its actual execution counter.
    pub(in crate::client::database) fn register_output_locator(
        &mut self,
        result: &super::ResultToken,
        column: usize,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<OutputLobToken> {
        self.admit(operation)?;
        let result = self.key(&result.inner)?;
        let (execution, statement) = self.live_locator_result(result)?;
        operation.execution(&self.identity, execution)?;
        operation.work.limits().check(
            Resource::Columns,
            column.checked_add(1).ok_or(Kind::Overflow)?,
        )?;
        let inner = self.register_locator(
            statement,
            Origin::Output { result, column },
            value,
            operation,
        )?;
        Ok(OutputLobToken { inner })
    }

    fn live_locator_statement(&self, key: Key) -> Result<u16> {
        let statement = self.statements.get(key)?;
        if !statement.valid {
            return Err(Kind::StaleResource.into());
        }
        if statement.rpb_state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        Ok(statement.rpb)
    }

    fn live_locator_result(&self, key: Key) -> Result<(Key, Key)> {
        let result = self.results.get(key)?;
        let execution = self.executions.get(result.parent)?;
        if !result.valid || !execution.valid {
            return Err(Kind::StaleResource.into());
        }
        if result.state != RemoteState::Live || execution.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        self.live_locator_statement(execution.parent)?;
        Ok((result.parent, execution.parent))
    }

    /// Keep an admitted handle unique within its RPB until the matching resource is reclaimed.
    fn register_locator(
        &mut self,
        statement: Key,
        origin: Origin,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<Token> {
        let rpb = self.live_locator_statement(statement)?;
        // Opening databases without LOB use should not reserve locator backing.
        let pending = if self.locators.is_none() {
            let count =
                usize::try_from(self.limits.get(Resource::Locators)).map_err(|_| Kind::Overflow)?;
            Some(Slots::new(count, &self.ledger, operation.work())?)
        } else {
            None
        };
        let slots = self
            .locators
            .as_ref()
            .or(pending.as_ref())
            .ok_or(Kind::Internal)?;
        for slot in &slots.values {
            operation.work.charge(1)?;
            let Some(entry) = slot.value.as_ref().filter(|entry| entry.rpb == rpb) else {
                continue;
            };
            let same_marker = matches!(
                (origin, entry.origin),
                (Origin::Input { marker }, Origin::Input { marker: existing }) if marker == existing
            );
            if same_marker || *entry.value.handle == *value.handle {
                return Err(Kind::Busy.into());
            }
        }
        let key = slots.vacant(&mut operation.work)?;
        let token = self.token(key, &mut operation.work)?;
        let lease = self.ledger.lease(0, 1)?;
        if let Some(slots) = pending {
            self.locators = Some(slots);
        }
        let slots = self
            .locators
            .as_mut()
            .expect("admitted or installed locator slots");
        slots.values[key.slot].value = Some(Locator {
            statement,
            rpb,
            origin,
            value,
            state: RemoteState::Live,
            _lease: lease,
        });
        Ok(token)
    }

    fn locator_key(&self, token: LocatorTokenRef<'_>) -> Result<Key> {
        let key = self.key(token.token())?;
        if !matches!(
            (token, self.locator_slots()?.get(key)?.origin),
            (LocatorTokenRef::Input(_), Origin::Input { .. })
                | (LocatorTokenRef::Output(_), Origin::Output { .. })
        ) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(key)
    }

    fn locator_slots(&self) -> Result<&Slots<Locator>> {
        self.locators
            .as_ref()
            .ok_or_else(|| Kind::StaleResource.into())
    }

    /// Preserve RPB ownership while any locator still holds it, including a pending free.
    pub(super) fn locator_rpb_occupied(
        &self,
        id: u16,
        work: &mut OperationWork<'_>,
    ) -> Result<bool> {
        if let Some(slots) = &self.locators {
            for slot in &slots.values {
                work.charge(1)?;
                if slot.value.as_ref().is_some_and(|entry| entry.rpb == id) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Borrow the signed handle and checked statement/column context without detaching authority.
    pub(in crate::client::database) fn locator_context(
        &self,
        token: LocatorTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<LocatorContext<'_>> {
        self.admit(operation)?;
        let key = self.locator_key(token)?;
        let entry = self.locator_slots()?.get(key)?;
        if entry.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        let handle = self.live_locator_statement(entry.statement)?;
        if handle != entry.rpb {
            return Err(Kind::WrongOwner.into());
        }
        let column = match entry.origin {
            Origin::Input { .. } => {
                operation.control(&self.identity)?;
                None
            }
            Origin::Output { result, column } => {
                let (execution, statement) = self.live_locator_result(result)?;
                operation.control_or_execution(&self.identity, execution)?;
                if statement != entry.statement {
                    return Err(Kind::WrongOwner.into());
                }
                Some((DescriptorRole::Columns, column))
            }
        };
        Ok(LocatorContext {
            target: LobTarget {
                statement: StatementTarget {
                    instance: 0,
                    handle: WireHandle::new(handle),
                },
                handle: &entry.value.handle,
                column,
            },
            kind: entry.value.kind,
            ccsid: entry.value.ccsid,
            maximum: entry.value.maximum,
        })
    }

    /// First mark a pending free; a failed or dropped exchange must retain the slot.
    pub(in crate::client::database) fn locator_free_attempted(
        &mut self,
        token: LocatorTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        operation.control(&self.identity)?;
        self.locator_context(token, operation)?;
        let key = self.locator_key(token)?;
        self.generation(self.locator_slots()?, key)?;
        let slots = self.locators.as_mut().ok_or(Kind::StaleResource)?;
        slots.get_mut(key)?.state.delete_attempted()
    }

    /// Only the consumer of the matching complete free acknowledgement may reclaim this slot.
    pub(in crate::client::database) fn locator_free_acknowledged(
        &mut self,
        token: LocatorTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.locator_key(token)?;
        let generation = self.generation(self.locator_slots()?, key)?;
        let slots = self.locators.as_mut().ok_or(Kind::StaleResource)?;
        slots.get_mut(key)?.state.deleted()?;
        slots.remove(key, generation);
        Ok(())
    }
}
