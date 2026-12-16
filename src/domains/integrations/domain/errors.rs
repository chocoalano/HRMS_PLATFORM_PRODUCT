//! Why an endpoint was not saved, or a delivery not sent again.

use super::policies::UrlRefusal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegrationRefusal {
    BadUrl(UrlRefusal),
    /// A first save needs a secret, and a new one needs enough characters.
    WeakSecret,
    NoEndpoint,
    /// The own reader is chosen with no address to send the receipt to.
    NoReaderUrl,
    UnknownDelivery,
    /// Only a delivery in the failed queue is sent again.
    NotFailed,
    /// The reader is switched on without saying that receipt files may leave the application.
    NeedsDeclaration,
    /// A provider or a sandbox answer that is not one of those there are.
    BadProvider,
}
