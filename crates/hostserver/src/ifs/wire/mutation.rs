//! Single-request path mutations follow the ACS File request classes (IFS F5).
use super::*;

pub(crate) const REPLY_BYTES: usize = 20 + 4;

#[derive(Clone, Copy)]
pub(crate) enum PathAction {
    CreateDirectory,
    DeleteFile,
    RemoveDirectory,
}

pub(crate) fn path_request(
    action: PathAction,
    name: &SecretBytes,
    ccsid: u16,
    limits: WireLimits,
) -> Result<Request> {
    let (id, width, name_point) = match action {
        PathAction::CreateDirectory => (0x000d, 8, 1),
        PathAction::DeleteFile => (0x000c, 8, 2),
        PathAction::RemoveDirectory => (0x000e, 10, 1),
    };
    let mut template = [0; 10];
    template[2..4].copy_from_slice(&ccsid.to_be_bytes());
    template[4..8].copy_from_slice(&1_u32.to_be_bytes());
    Request::new(
        id,
        &template[..width],
        &[(name_point, name.expose())],
        limits,
    )
}

pub(crate) fn rename_request(
    source: &SecretBytes,
    destination: &SecretBytes,
    ccsid: u16,
    replace: bool,
    limits: WireLimits,
) -> Result<Request> {
    let mut template = [0; 16];
    template[2..4].copy_from_slice(&ccsid.to_be_bytes());
    template[4..6].copy_from_slice(&ccsid.to_be_bytes());
    template[6..10].copy_from_slice(&1_u32.to_be_bytes());
    template[10..14].copy_from_slice(&1_u32.to_be_bytes());
    template[14..16].copy_from_slice(&u16::from(replace).to_be_bytes());
    Request::new(
        0x000f,
        &template,
        &[(3, source.expose()), (4, destination.expose())],
        limits,
    )
}

/// Only a fully matched File status reply can establish mutation success or refusal.
pub(crate) fn reply(raw: &[u8], correlation: u32, limits: WireLimits) -> Result<u16> {
    let view = file_frame(raw, correlation, limits)?;
    if view.header().request_id() != RETURN_CODE_REPLY {
        return Err(Error::new(E::UnexpectedReply));
    }
    terminal_code(view.expose_template(), view.parameters()?.len())
}
