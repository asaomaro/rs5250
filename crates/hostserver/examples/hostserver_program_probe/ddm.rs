//! The DDM verification scope ends at authentication and local shutdown (DDM D6).
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{Client, DdmOptions},
};

pub(super) const RECEIPT_CAP: usize = 512;
const STEPS: [&str; 2] = ["ddm_authenticated", "ddm_closed"];

pub(super) fn options(ccsid: u16, timeout: Duration) -> Result<DdmOptions, ()> {
    DdmOptions::new(u32::from(ccsid))
        .and_then(|options| options.with_timeout(timeout))
        .map_err(|_| ())
}

fn receipt(confirmed: usize, failure: Option<&'static str>) -> (Value, u8) {
    let ok = confirmed == STEPS.len();
    let error = failure.map(|kind| json!({"step":STEPS[confirmed],"kind":kind}));
    (
        json!({"version":1,"scenario":"ddm","ok":ok,"steps":&STEPS[..confirmed],"failure":error}),
        u8::from(!ok),
    )
}

pub(super) fn early_failure() -> Value {
    receipt(0, Some("unavailable")).0
}

pub(super) async fn run(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    options: DdmOptions,
) -> (Value, u8) {
    let ddm = match client.connect_ddm(options, credentials, factor).await {
        Ok(ddm) => ddm,
        Err(_) => return receipt(0, Some("unavailable")),
    };
    match ddm.close().await {
        Ok(()) => receipt(STEPS.len(), None),
        Err(_) => receipt(1, Some("local_close")),
    }
}
