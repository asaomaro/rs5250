//! Protocol credentials and explicit-seed calculations (20261116-native-hostserver-auth-core D2/D3).
//! SignonConverter and AS400ImplRemote facts define these rules; they are separate from generic CCSID text.
mod conversion;
mod credentials;
mod des;
mod sha;
mod substitute;

pub use credentials::{AdditionalFactor, Credentials, Password, PasswordLevel, Seed, UserId};
pub use substitute::{Substitute, password_substitute};
