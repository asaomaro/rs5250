//! Each explicit mutation is sent once and produces one checked terminal outcome (IFS D5).
use super::*;
use crate::ifs::{
    IfsPath,
    wire::{
        Request,
        directory::selection,
        mutation::{self as packets, PathAction},
    },
};

/// Renaming preserves an existing destination unless replacement is expressly selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IfsRenamePolicy {
    #[default]
    NoReplace,
    Replace,
}

#[derive(Debug)]
pub enum IfsMutationOutcome {
    Acknowledged,
    NotSent(IfsFailure),
    Refused(IfsFailure),
    Unknown(IfsFailure),
}

impl IfsMutationOutcome {
    fn from_failure(error: IfsFailure) -> Self {
        if error.delivery() == Delivery::NotSent {
            Self::NotSent(error)
        } else if matches!(error.kind(), IfsFailureKind::HostRefused { .. }) {
            Self::Refused(error)
        } else {
            Self::Unknown(error)
        }
    }
}

impl IfsClient {
    /// Create one directory under an existing parent.
    pub async fn create_directory(&mut self, path: &IfsPath) -> IfsMutationOutcome {
        self.path_mutation(path, PathAction::CreateDirectory).await
    }

    /// Delete the selected file entry with the File service's file-delete request.
    pub async fn delete_file(&mut self, path: &IfsPath) -> IfsMutationOutcome {
        self.path_mutation(path, PathAction::DeleteFile).await
    }

    /// Request non-recursive removal of the selected directory.
    pub async fn remove_directory(&mut self, path: &IfsPath) -> IfsMutationOutcome {
        self.path_mutation(path, PathAction::RemoveDirectory).await
    }

    /// Move an entry while preserving an existing destination.
    pub async fn rename(&mut self, source: &IfsPath, destination: &IfsPath) -> IfsMutationOutcome {
        self.rename_with_policy(source, destination, IfsRenamePolicy::NoReplace)
            .await
    }

    /// Move an entry with caller-selected replacement intent.
    pub async fn rename_with_policy(
        &mut self,
        source: &IfsPath,
        destination: &IfsPath,
        policy: IfsRenamePolicy,
    ) -> IfsMutationOutcome {
        let stage = IfsStage::Rename;
        let deadline = Deadline::after(self.metadata.operation_timeout);
        if source.is_root() || destination.is_root() || source.expose() == destination.expose() {
            return IfsMutationOutcome::NotSent(IfsFailure::input(
                stage,
                Error::new(ErrorKind::InvalidField),
            ));
        }
        let codec = self.path_codec();
        let request = selection(source, codec, false).and_then(|source| {
            let destination = selection(destination, codec, false)?;
            packets::rename_request(
                &source,
                &destination,
                self.metadata.path_ccsid,
                policy == IfsRenamePolicy::Replace,
                self.limits,
            )
        });
        self.mutation(request, stage, deadline).await
    }

    async fn path_mutation(&mut self, path: &IfsPath, action: PathAction) -> IfsMutationOutcome {
        let stage = match action {
            PathAction::CreateDirectory => IfsStage::CreateDirectory,
            PathAction::DeleteFile => IfsStage::DeleteFile,
            PathAction::RemoveDirectory => IfsStage::RemoveDirectory,
        };
        let deadline = Deadline::after(self.metadata.operation_timeout);
        if path.is_root() {
            return IfsMutationOutcome::NotSent(IfsFailure::input(
                stage,
                Error::new(ErrorKind::InvalidField),
            ));
        }
        let request = selection(path, self.path_codec(), false).and_then(|name| {
            packets::path_request(action, &name, self.metadata.path_ccsid, self.limits)
        });
        self.mutation(request, stage, deadline).await
    }

    async fn mutation(
        &mut self,
        request: Result<Request, Error>,
        stage: IfsStage,
        deadline: Deadline,
    ) -> IfsMutationOutcome {
        match self.mutation_reply(request, stage, deadline).await {
            Ok(()) => IfsMutationOutcome::Acknowledged,
            Err(error) => IfsMutationOutcome::from_failure(error),
        }
    }

    async fn mutation_reply(
        &mut self,
        request: Result<Request, Error>,
        stage: IfsStage,
        deadline: Deadline,
    ) -> Result<(), IfsFailure> {
        let request = request.map_err(|error| IfsFailure::input(stage, error))?;
        transfer::check_deadline(deadline, stage, Delivery::NotSent)?;
        let limits = self.limits;
        let mut exchange = self
            .conversation(stage)?
            .begin_exchange(|correlation| Ok(request.bind(correlation)), deadline, PHASE)
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let raw = exchange
            .next_bounded_frame(packets::REPLY_BYTES)
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let code = packets::reply(raw.expose(), exchange.correlation(), limits)
            .map_err(|error| IfsFailure::invalid(stage, error))?;
        transfer::check_deadline(deadline, stage, Delivery::ReplyReceived)?;
        if code != 0 {
            return Err(transfer::refusal(exchange, stage, code, raw)?);
        }
        transfer::finish(exchange, stage)
    }
}
