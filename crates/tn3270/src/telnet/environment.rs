//! Only explicitly configured device attributes are available to NEW-ENVIRON (D1).
use ts5250_base::telnet_environment::{self, EnvironmentError};
use zeroize::Zeroizing;

use super::TelnetError;
use crate::terminal::TerminalOptions;

pub(super) fn response(
    request: &[u8],
    options: &TerminalOptions,
) -> Result<Zeroizing<Vec<u8>>, TelnetError> {
    let environment = options.environment();
    let page = environment.map(|v| v.code_page.to_string());
    let charset = environment.map(|v| v.char_set.to_string());
    let variables: [(&[u8], Option<&str>); 4] = [
        (b"KBDTYPE", environment.map(|v| v.kbd_type)),
        (b"CODEPAGE", page.as_deref()),
        (b"CHARSET", charset.as_deref()),
        (b"DEVNAME", options.device_name()),
    ];
    telnet_environment::reply(request, &variables).map_err(|error| match error {
        EnvironmentError::Malformed => TelnetError::InvalidSubnegotiation,
        EnvironmentError::Limit => TelnetError::SubnegotiationLimit,
        EnvironmentError::Allocation => TelnetError::Allocation,
    })
}
