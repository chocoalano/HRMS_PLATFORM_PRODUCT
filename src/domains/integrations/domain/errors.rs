//! Why an endpoint was not saved, or a delivery not sent again.

use super::policies::UrlRefusal;
use super::reconciliation::ListRefusal;
use super::secret_ref::SecretRefusal;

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

/// Why a subscription was not saved, or a delivery of one not sent again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionRefusal {
    /// The person does not manage integrations over the whole company.
    NotAllowed,
    UnknownSubscription,
    UnknownDelivery,
    /// Only a failed delivery is sent again.
    NotFailed,
    /// The subscription is switched off.
    Inactive,
    BadName,
    BadUrl(UrlRefusal),
    BadPattern,
    /// `*` was asked for without saying that everything may leave.
    UnconfirmedEverything,
    BadSecret(SecretRefusal),
    TooMany,
}

/// Why the queue of failed deliveries did not do what was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeadLetterRefusal {
    /// The person does not manage integrations over the whole company.
    NotAllowed,
    /// There is no failed item of that number.
    NotFailed,
    /// The subscription it belongs to is switched off.
    Inactive,
    NoReason,
    ReasonTooLong,
    /// More items than one call takes.
    TooMany,
}

/// Why a reconciliation was not run, or what was missing not sent again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconciliationRefusal {
    /// The person does not manage integrations over the whole company.
    NotAllowed,
    UnknownSubscription,
    UnknownRun,
    /// The subscription is switched off.
    Inactive,
    /// The window ends where it starts or before.
    BadWindow,
    /// More events than a run takes.
    WindowTooLarge,
    BadList(ListRefusal),
    /// An internal run has made what was missing already.
    NotAListRun,
    AlreadyRedelivered,
}
