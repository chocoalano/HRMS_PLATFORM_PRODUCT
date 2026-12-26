//! Integrations: what is delivered to other systems, and what they send in. Delivered are a tenant's
//! accounting system (an endpoint with a secret that signs what is sent, a delivery for each
//! hand-over of a payroll period, tries again after 1, 5, 30, 120 and 720 minutes, a failed queue
//! with a manual resend, and the signed ping that tests the endpoint) and the tenant's webhook
//! subscriptions: each event of the outbox is passed to those that ask for it, and sent to each on
//! its own. Sent in are signed webhooks: stored once in the tenant's inbox and handed afterwards to
//! the consumer registered for them. A reconciliation makes the deliveries that were never made and
//! compares what was sent with the list of event ids a subscriber gives; what it lacks is sent again.
//! The routes of the bearer API are not here.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It does
//! not know payroll or the employee records: what a delivery's end means is told through `Outcomes`,
//! and what is sent in is taken by an `InboundConsumer`, both registered by the application.

pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

mod application {
    pub mod commands;
    pub mod jobs;
    pub mod ports;

    pub mod services {
        pub mod deliver_events;
        pub mod deliver_webhooks;
        pub mod manage_dead_letters;
        pub mod manage_endpoint;
        pub mod manage_incidents;
        pub mod manage_subscriptions;
        pub mod process_inbox;
        pub mod purge_old;
        pub mod read_health;
        pub mod read_receipt;
        pub mod receive_webhook;
        pub mod reconcile_events;
        pub mod share_figures;
    }
}

mod domain {
    mod dead_letter;
    mod delivery;
    mod endpoint;
    pub mod errors;
    mod events;
    pub mod health;
    pub mod inbox;
    pub mod incident;
    mod outbound;
    pub mod patterns;
    pub mod policies;
    pub mod receipt;
    pub mod reconciliation;
    pub mod repositories;
    pub mod retention;
    pub mod secret_ref;
    pub mod subscription;
    pub mod webhook_delivery;

    #[cfg(test)]
    pub use dead_letter::HIDDEN;
    pub use dead_letter::{BULK_MAX, DeadLetter, LIST_MAX, Masked, REASON_MAX, Source, mask, mask_notice};
    pub use delivery::{Delivery, DeliveryStatus, Outcome, Outgoing};
    pub use endpoint::{Endpoint, Target};
    pub use errors::{
        DeadLetterRefusal, HealthRefusal, IncidentRefusal, IntegrationRefusal, ReconciliationRefusal,
        SubscriptionRefusal,
    };
    pub use events::{AuditAction, AuditEntry};
    pub use health::{Connection, ConnectionKind, Health, HealthStatus, Known, Latency};
    pub use inbox::{
        Consumed, EVENT_ID_MAX, INBOX_BATCH, INBOX_LEASE_MINUTES, INBOX_TRIES, InboxEvent, InboxStatus, NewInbox,
        authentic, retry_after, scrubbed,
    };
    pub use incident::{
        Clock, Incident, IncidentKind, IncidentStatus, NOTE_MAX, Phase, Reference, ReferenceKind, Severity,
        TARGET_MAX_MINUTES, TITLE_MAX, Targets, Tracked, who,
    };
    pub use outbound::{Answer, Signed, Silence};
    pub use policies::{SECRET_MAX, SECRET_MIN, UrlRefusal, check_url, is_public, secret_ok, signature, wait_after};
    pub use reconciliation::{
        BadRow, Kind, ListRefusal, ListRow, MAX_BYTES, MAX_IDS, NewRun, Outcome as Reconciled,
        PAYROLL_RECONCILIATION_PATH, Problem, REPORTED_ROWS, Resent, Run, Window, compare, normalize, parse_ids,
    };
    // Named here, so that nothing above this module spells a path that reads as the delivery layer.
    pub use receipt::{
        READ_EVENT, READER_CONTRACT, READER_DECLARATION, ReaderProvider, ReaderSettings, ReaderTarget, Reading,
        ReceiptFile, SandboxReading, Unread, digest, parse_reading,
    };
    pub use webhook_delivery::{
        Held, NewWebhook, PER_SUBSCRIPTION, PREVIOUS_SIGNATURE_HEADER, Tried, WebhookDelivery, WebhookStatus, made_for,
        owed, previous_still_signs,
    };
}

mod infrastructure {
    pub mod dead_letters_accounting;
    pub mod dead_letters_inbox;
    pub mod dead_letters_notifications;
    pub mod dead_letters_outbox;
    pub mod dead_letters_webhooks;
    pub mod health_probes;
    pub mod http_receiver;
    pub mod incident_watch;
    pub mod mappers;
    pub mod platform_people;
    pub mod postgres_dead_letter_action_repository;
    pub mod postgres_delivery_repository;
    pub mod postgres_endpoint_repository;
    pub mod postgres_inbox_repository;
    pub mod postgres_incident_repository;
    pub mod postgres_reader_repository;
    pub mod postgres_reconciliation_repository;
    pub mod postgres_retention_repository;
    pub mod postgres_subscription_repository;
    pub mod postgres_webhook_delivery_repository;
    pub mod process_variables;
    pub mod published_events;
    pub mod receipt_readers;
    pub mod records;
    pub mod registered_consumers;
    pub mod registered_fanout;
    pub mod registered_outcomes;
    pub mod signed_http;
    pub mod tenant_directory;
    pub mod tenant_journal;
    pub mod webhook_operators;
    pub mod webhook_sender;
}

use std::collections::HashMap;

use infrastructure::dead_letters_accounting::AccountingDeadLetters;
use infrastructure::dead_letters_inbox::InboxDeadLetters;
use infrastructure::dead_letters_notifications::NotificationDeadLetters;
use infrastructure::dead_letters_outbox::OutboxDeadLetters;
use infrastructure::dead_letters_webhooks::WebhookDeadLetters;
use infrastructure::health_probes::PostgresHealthProbes;
use infrastructure::http_receiver::HttpReceiver;
use infrastructure::incident_watch::{BellManagers, FailedCounts};
use infrastructure::platform_people::PlatformPeople;
use infrastructure::postgres_delivery_repository::PostgresDeliveryRepository;
use infrastructure::postgres_endpoint_repository::PostgresEndpointRepository;
use infrastructure::postgres_inbox_repository::PostgresInboxRepository;
use infrastructure::postgres_incident_repository::PostgresIncidentRepository;
use infrastructure::postgres_reader_repository::PostgresReaderRepository;
use infrastructure::postgres_reconciliation_repository::PostgresReconciliationRepository;
use infrastructure::postgres_retention_repository::PostgresRetentionRepository;
use infrastructure::postgres_subscription_repository::PostgresSubscriptionRepository;
use infrastructure::postgres_webhook_delivery_repository::PostgresWebhookDeliveryRepository;
use infrastructure::process_variables::ProcessVariables;
use infrastructure::published_events::OutboxEvents;
use infrastructure::receipt_readers::ReceiptReaders;
use infrastructure::registered_consumers::RegisteredConsumers;
use infrastructure::registered_outcomes::RegisteredOutcomes;
use infrastructure::tenant_directory::TenantDirectory;
use infrastructure::tenant_journal::TenantJournal;
use infrastructure::webhook_operators::WebhookOperators;
use infrastructure::webhook_sender::WebhookSender;

pub use application::commands::{
    Draft, EndpointCommand, IncidentDraft, Incoming, ReaderCommand, SECRET_FIELDS, SubscriptionChange,
    SubscriptionDraft,
};
pub use application::ports::{
    Answering, Bell, DeadLetterPorts, DeadLetters, FailedItems, HealthPorts, HealthProbes, InboundConsumer,
    InboundConsumers, InboxPorts, IncidentPorts, Outcomes, Ports, PublishedEvents, ReceiptReader, ReconciliationPorts,
    RetentionPorts, WebhookPorts,
};
pub use application::services::share_figures::DeliveryLine;
pub use application::services::{
    deliver_events, deliver_webhooks, manage_endpoint, manage_subscriptions, read_receipt, share_figures,
};
pub use application::services::{
    manage_dead_letters, manage_incidents, process_inbox, purge_old, read_health, receive_webhook, reconcile_events,
};
pub use domain::SubscriptionRefusal;
pub use domain::patterns::{Coverage, MAX_PATTERNS, coverage};
pub use domain::retention::{Cutoffs, Purged, RECONCILIATION_REACH_DAYS};
pub use domain::secret_ref::{ENV_PREFIX, SecretRefusal, tenant_prefix};
pub use domain::subscription::{MAX_SUBSCRIPTIONS, Subscription};
pub use domain::{
    Answer, Delivery, DeliveryStatus, Endpoint, IntegrationRefusal, Outcome, READ_EVENT, READER_CONTRACT,
    READER_DECLARATION, ReaderProvider, ReaderSettings, ReaderTarget, Reading, ReceiptFile, SandboxReading, Signed,
    Silence, Target, Unread, UrlRefusal, check_url, digest, is_public, parse_reading, secret_ok, signature, wait_after,
};
pub use domain::{BULK_MAX, DeadLetter, DeadLetterRefusal, LIST_MAX, Masked, REASON_MAX, Source};
pub use domain::{
    BadRow, Kind, ListRefusal, ListRow, MAX_BYTES, MAX_IDS, NewRun, PAYROLL_RECONCILIATION_PATH, Problem,
    REPORTED_ROWS, Reconciled, ReconciliationRefusal, Resent, Run, Window, compare, normalize, parse_ids,
};
pub use domain::{
    Clock, Connection, ConnectionKind, Health, HealthRefusal, HealthStatus, Incident, IncidentKind, IncidentRefusal,
    IncidentStatus, Known, Latency, NOTE_MAX, Phase, Reference, ReferenceKind, SECRET_MAX, SECRET_MIN, Severity,
    TARGET_MAX_MINUTES, TITLE_MAX, Targets, Tracked, who,
};
pub use domain::{Consumed, InboxEvent, InboxStatus};
pub use domain::{WebhookDelivery, WebhookStatus};
pub use infrastructure::registered_fanout::WebhookFanout;
pub use infrastructure::signed_http::SignedHttp;

/// The ports of the queue of failed deliveries: one for each source.
pub fn dead_letter_ports() -> DeadLetterAdapters {
    DeadLetterAdapters {
        outbox: OutboxDeadLetters,
        webhooks: WebhookDeadLetters,
        accounting: AccountingDeadLetters,
        inbox: InboxDeadLetters,
        notifications: NotificationDeadLetters,
        journal: TenantJournal,
        operators: WebhookOperators,
    }
}

pub struct DeadLetterAdapters {
    outbox: OutboxDeadLetters,
    webhooks: WebhookDeadLetters,
    accounting: AccountingDeadLetters,
    inbox: InboxDeadLetters,
    notifications: NotificationDeadLetters,
    journal: TenantJournal,
    operators: WebhookOperators,
}

impl DeadLetterPorts for DeadLetterAdapters {
    type Journal = TenantJournal;
    type Operators = WebhookOperators;

    fn dead_letters(&self, source: Source) -> &dyn DeadLetters {
        match source {
            Source::Outbox => &self.outbox,
            Source::Webhook => &self.webhooks,
            Source::Accounting => &self.accounting,
            Source::Inbox => &self.inbox,
            Source::Notification => &self.notifications,
        }
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn operators(&self) -> &Self::Operators {
        &self.operators
    }
}

/// The ports of the health of the connections: what is counted of each, and who may look.
pub fn health_ports() -> HealthAdapters {
    HealthAdapters {
        probes: PostgresHealthProbes,
        operators: WebhookOperators,
    }
}

pub struct HealthAdapters {
    probes: PostgresHealthProbes,
    operators: WebhookOperators,
}

impl HealthPorts for HealthAdapters {
    type Probes = PostgresHealthProbes;
    type Operators = WebhookOperators;

    fn probes(&self) -> &Self::Probes {
        &self.probes
    }

    fn operators(&self) -> &Self::Operators {
        &self.operators
    }
}

/// The ports of the incidents: their table, the trail, whoever may manage them, the bells, and the
/// queue of failed items that opens one.
pub fn incident_ports() -> IncidentAdapters {
    IncidentAdapters {
        incidents: PostgresIncidentRepository,
        journal: TenantJournal,
        operators: WebhookOperators,
        bell: BellManagers,
        failed: FailedCounts,
        people: PlatformPeople,
    }
}

pub struct IncidentAdapters {
    incidents: PostgresIncidentRepository,
    journal: TenantJournal,
    operators: WebhookOperators,
    bell: BellManagers,
    failed: FailedCounts,
    people: PlatformPeople,
}

impl IncidentPorts for IncidentAdapters {
    type Incidents = PostgresIncidentRepository;
    type Journal = TenantJournal;
    type Operators = WebhookOperators;
    type Bell = BellManagers;
    type Failed = FailedCounts;
    type People = PlatformPeople;

    fn incidents(&self) -> &Self::Incidents {
        &self.incidents
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn operators(&self) -> &Self::Operators {
        &self.operators
    }

    fn bell(&self) -> &Self::Bell {
        &self.bell
    }

    fn failed(&self) -> &Self::Failed {
        &self.failed
    }

    fn people(&self) -> &Self::People {
        &self.people
    }
}

/// The ports of the reconciliation: the outbox, the subscriptions and their deliveries, and the runs.
pub fn reconciliation_ports() -> ReconciliationAdapters {
    ReconciliationAdapters {
        runs: PostgresReconciliationRepository,
        events: OutboxEvents,
        subscriptions: PostgresSubscriptionRepository,
        webhooks: PostgresWebhookDeliveryRepository,
        journal: TenantJournal,
        operators: WebhookOperators,
    }
}

pub struct ReconciliationAdapters {
    runs: PostgresReconciliationRepository,
    events: OutboxEvents,
    subscriptions: PostgresSubscriptionRepository,
    webhooks: PostgresWebhookDeliveryRepository,
    journal: TenantJournal,
    operators: WebhookOperators,
}

impl ReconciliationPorts for ReconciliationAdapters {
    type Runs = PostgresReconciliationRepository;
    type Events = OutboxEvents;
    type Subscriptions = PostgresSubscriptionRepository;
    type Webhooks = PostgresWebhookDeliveryRepository;
    type Journal = TenantJournal;
    type Operators = WebhookOperators;

    fn runs(&self) -> &Self::Runs {
        &self.runs
    }

    fn events(&self) -> &Self::Events {
        &self.events
    }

    fn subscriptions(&self) -> &Self::Subscriptions {
        &self.subscriptions
    }

    fn webhooks(&self) -> &Self::Webhooks {
        &self.webhooks
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn operators(&self) -> &Self::Operators {
        &self.operators
    }
}

/// The ports of the retention: what it lets go of, and the trail that says so.
pub fn retention_ports() -> RetentionAdapters {
    RetentionAdapters {
        retention: PostgresRetentionRepository,
        journal: TenantJournal,
    }
}

pub struct RetentionAdapters {
    retention: PostgresRetentionRepository,
    journal: TenantJournal,
}

impl RetentionPorts for RetentionAdapters {
    type Retention = PostgresRetentionRepository;
    type Journal = TenantJournal;

    fn retention(&self) -> &Self::Retention {
        &self.retention
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }
}

/// The ports of the inbox, with the consumers the application registered.
pub fn inbox_ports() -> InboxAdapters {
    InboxAdapters {
        inbox: PostgresInboxRepository,
        consumers: RegisteredConsumers,
        journal: TenantJournal,
        directory: TenantDirectory,
    }
}

pub struct InboxAdapters {
    inbox: PostgresInboxRepository,
    consumers: RegisteredConsumers,
    journal: TenantJournal,
    directory: TenantDirectory,
}

impl InboxPorts for InboxAdapters {
    type Inbox = PostgresInboxRepository;
    type Consumers = RegisteredConsumers;
    type Journal = TenantJournal;
    type Directory = TenantDirectory;

    fn inbox(&self) -> &Self::Inbox {
        &self.inbox
    }

    fn consumers(&self) -> &Self::Consumers {
        &self.consumers
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }
}

/// The ports of the webhook subscriptions, with the process's own variables.
pub fn webhook_ports() -> WebhookAdapters {
    webhook_adapters(laravel::config().app.env.is_production(), None)
}

/// The same, told how strictly to treat addresses and what the variables hold, for a test.
pub fn webhook_ports_with(strict: bool, variables: HashMap<String, String>) -> WebhookAdapters {
    webhook_adapters(strict, Some(variables))
}

fn webhook_adapters(strict: bool, given: Option<HashMap<String, String>>) -> WebhookAdapters {
    WebhookAdapters {
        subscriptions: PostgresSubscriptionRepository,
        webhooks: PostgresWebhookDeliveryRepository,
        journal: TenantJournal,
        sender: WebhookSender { strict },
        operators: WebhookOperators,
        variables: ProcessVariables { given },
        bell: BellManagers,
    }
}

pub struct WebhookAdapters {
    subscriptions: PostgresSubscriptionRepository,
    webhooks: PostgresWebhookDeliveryRepository,
    journal: TenantJournal,
    sender: WebhookSender,
    operators: WebhookOperators,
    variables: ProcessVariables,
    bell: BellManagers,
}

impl WebhookPorts for WebhookAdapters {
    type Subscriptions = PostgresSubscriptionRepository;
    type Webhooks = PostgresWebhookDeliveryRepository;
    type Journal = TenantJournal;
    type Sender = WebhookSender;
    type Operators = WebhookOperators;
    type Variables = ProcessVariables;
    type Bell = BellManagers;

    fn subscriptions(&self) -> &Self::Subscriptions {
        &self.subscriptions
    }

    fn webhooks(&self) -> &Self::Webhooks {
        &self.webhooks
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn sender(&self) -> &Self::Sender {
        &self.sender
    }

    fn operators(&self) -> &Self::Operators {
        &self.operators
    }

    fn variables(&self) -> &Self::Variables {
        &self.variables
    }

    fn bell(&self) -> &Self::Bell {
        &self.bell
    }

    fn strict(&self) -> bool {
        self.sender.strict
    }
}

/// The ports the use cases work through: the tenant's database and the accounting system.
pub fn ports() -> IntegrationPorts {
    IntegrationPorts {
        endpoints: PostgresEndpointRepository,
        deliveries: PostgresDeliveryRepository,
        journal: TenantJournal,
        receiver: HttpReceiver {
            strict: laravel::config().app.env.is_production(),
        },
        outcomes: RegisteredOutcomes,
        directory: TenantDirectory,
        readers: PostgresReaderRepository,
        reader: ReceiptReaders {
            strict: laravel::config().app.env.is_production(),
        },
    }
}

/// The ports with the network told how strictly to treat addresses, for a test that has none.
pub fn ports_with(strict: bool) -> IntegrationPorts {
    IntegrationPorts {
        receiver: HttpReceiver { strict },
        reader: ReceiptReaders { strict },
        ..ports()
    }
}

/// The real ports, named so that a domain that uses this one can hold them among its own.
pub struct IntegrationPorts {
    endpoints: PostgresEndpointRepository,
    deliveries: PostgresDeliveryRepository,
    journal: TenantJournal,
    receiver: HttpReceiver,
    outcomes: RegisteredOutcomes,
    directory: TenantDirectory,
    readers: PostgresReaderRepository,
    reader: ReceiptReaders,
}

impl Ports for IntegrationPorts {
    type Endpoints = PostgresEndpointRepository;
    type Deliveries = PostgresDeliveryRepository;
    type Journal = TenantJournal;
    type Receiver = HttpReceiver;
    type Outcomes = RegisteredOutcomes;
    type Directory = TenantDirectory;
    type Readers = PostgresReaderRepository;
    type Reader = ReceiptReaders;

    fn endpoints(&self) -> &Self::Endpoints {
        &self.endpoints
    }

    fn deliveries(&self) -> &Self::Deliveries {
        &self.deliveries
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn receiver(&self) -> &Self::Receiver {
        &self.receiver
    }

    fn outcomes(&self) -> &Self::Outcomes {
        &self.outcomes
    }

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }

    fn readers(&self) -> &Self::Readers {
        &self.readers
    }

    fn reader(&self) -> &Self::Reader {
        &self.reader
    }

    fn strict(&self) -> bool {
        self.receiver.strict
    }
}

#[cfg(test)]
mod tests {
    mod dead_letter_tests;
    mod delivery_tests;
    mod endpoint_tests;
    mod health_tests;
    mod http_tests;
    mod inbox_tests;
    mod incident_tests;
    mod policy_tests;
    mod receipt_tests;
    mod reconciliation_tests;
    mod repository_tests;
    mod retention_tests;
    mod service_tests;
    mod share_figures_tests;
    mod subscription_tests;
    mod webhook_delivery_tests;
}
