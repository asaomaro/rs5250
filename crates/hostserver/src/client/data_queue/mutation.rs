//! Explicit mutations are sent once and require a checked common acknowledgment (DTAQ D4).
use super::*;
use crate::data_queue::{DataQueueCreateOptions, DataQueueKey, wire::mutation};

/// The host effect is confirmed only by an operation-specific acknowledgment or refusal.
#[derive(Debug)]
pub enum DataQueueMutationOutcome {
    Acknowledged,
    NotSent(DataQueueFailure),
    Refused(DataQueueFailure),
    Unknown(DataQueueFailure),
}

impl DataQueueClient {
    /// Add a raw entry, with an opaque key only when supplied by the caller.
    pub async fn send(
        &mut self,
        name: &DataQueueName,
        body: &[u8],
        key: Option<&DataQueueKey>,
    ) -> DataQueueMutationOutcome {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let request = mutation::send_request(name, body, key, self.name_codec(), self.limits);
        self.mutate(request, deadline, DataQueueStage::Send, Some(key.is_some()))
            .await
    }

    /// Create one queue. An existing target remains untouched.
    pub async fn create(
        &mut self,
        name: &DataQueueName,
        options: DataQueueCreateOptions<'_>,
    ) -> DataQueueMutationOutcome {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let request = mutation::create_request(name, options, self.name_codec(), self.limits);
        self.mutate(request, deadline, DataQueueStage::Create, None)
            .await
    }

    /// Delete the explicitly named queue.
    pub async fn delete(&mut self, name: &DataQueueName) -> DataQueueMutationOutcome {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let request = mutation::delete_request(name, self.name_codec(), self.limits);
        self.mutate(request, deadline, DataQueueStage::Delete, None)
            .await
    }

    /// Clear all entries with the service's no-key request.
    pub async fn clear_all(&mut self, name: &DataQueueName) -> DataQueueMutationOutcome {
        self.clear(name, None).await
    }

    /// Clear entries selected by the supplied key.
    pub async fn clear_key(
        &mut self,
        name: &DataQueueName,
        key: &DataQueueKey,
    ) -> DataQueueMutationOutcome {
        self.clear(name, Some(key)).await
    }

    async fn clear(
        &mut self,
        name: &DataQueueName,
        key: Option<&DataQueueKey>,
    ) -> DataQueueMutationOutcome {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let stage = if key.is_some() {
            DataQueueStage::ClearKey
        } else {
            DataQueueStage::ClearAll
        };
        let request = mutation::clear_request(name, key, self.name_codec(), self.limits);
        self.mutate(request, deadline, stage, Some(key.is_some()))
            .await
    }

    async fn mutate(
        &mut self,
        request: Result<wire::Request, Error>,
        deadline: Deadline,
        stage: DataQueueStage,
        keyed: Option<bool>,
    ) -> DataQueueMutationOutcome {
        let request = match request {
            Ok(request) => request,
            Err(error) => {
                return DataQueueMutationOutcome::NotSent(DataQueueFailure::input(stage, error));
            }
        };
        match self
            .operate(
                request,
                deadline,
                stage,
                keyed,
                |_| Err(Error::new(E::UnexpectedReply)),
                |return_code| (return_code == 0xf000).then_some(()),
            )
            .await
        {
            Ok(()) => DataQueueMutationOutcome::Acknowledged,
            Err(error) if error.delivery() == Delivery::NotSent => {
                DataQueueMutationOutcome::NotSent(error)
            }
            Err(error) if matches!(error.kind(), DataQueueFailureKind::HostRefused { .. }) => {
                DataQueueMutationOutcome::Refused(error)
            }
            Err(error) => DataQueueMutationOutcome::Unknown(error),
        }
    }
}
