//! The language of a machine that sends on its own. Each brand's is kept behind this, so that what
//! it says reaches the rules of attendance as the same readings as any other log.

use laravel::time::civil::DateTime;

use super::{Readings, Zone};

/// A table of punches as a machine sent it.
pub struct Upload {
    /// How many lines it held, those that could not be read included.
    pub lines: usize,
    pub readings: Readings,
}

#[derive(Clone, Copy, Debug)]
pub enum MachineCommand {
    /// Ask again where it should send from.
    Resend,
    /// The time its clock should show.
    SetClock(DateTime),
}

pub trait MachineProtocolAdapter: Send + Sync {
    /// What a machine is told when it comes online. `stamp` is how far it has been heard.
    fn greeting(&self, serial: &str, stamp: Option<&str>, zone: Zone) -> String;

    /// The lines of a table of punches, or None for a table of something else.
    fn punches(&self, table: &str, body: &[u8], zone: Zone, reads_status: bool) -> Option<Upload>;

    /// A command in the machine's words.
    fn command(&self, command: MachineCommand) -> String;

    /// The answer to what was sent, saying how many lines of punches were taken in.
    fn accepted(&self, lines: Option<usize>) -> String;
}
