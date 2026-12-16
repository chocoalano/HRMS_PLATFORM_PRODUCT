//! Reads what an office's attendance machines recorded, keeps it on this computer until the server
//! has it, and sends it signed with the machine's key.

pub mod agent;
pub mod buffer;
pub mod config;
pub mod send;
pub mod source;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

/// One tap as it is kept and sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tap {
    pub pin: String,
    /// With the offset of the clock it was read from, such as `2026-12-14T07:55:00+07:00`.
    pub at: String,
    /// Empty when the source does not say.
    pub direction: String,
}
