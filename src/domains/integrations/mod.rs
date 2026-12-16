//! Integrations: what is delivered to other systems. Today that is a tenant's accounting system: an
//! endpoint with a secret that signs what is sent, a delivery for each hand-over of a payroll
//! period, tries again after 1, 5, 30, 120 and 720 minutes, a failed queue with a manual resend, and
//! the signed ping that tests the endpoint. Receiving is `employees`' signature webhook and the
//! routes of the bearer API; neither is here.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It does
//! not know payroll: what a delivery's end means to the domain it was for is told through `Outcomes`,
//! which the application registers.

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
        pub mod manage_endpoint;
        pub mod read_receipt;
    }
}

mod domain {
    mod delivery;
    mod endpoint;
    pub mod errors;
    mod events;
    mod outbound;
    pub mod policies;
    pub mod receipt;
    pub mod repositories;

    pub use delivery::{Delivery, DeliveryStatus, Outcome, Outgoing};
    pub use endpoint::{Endpoint, Target};
    pub use errors::IntegrationRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use outbound::{Answer, Signed, Silence};
    pub use policies::{UrlRefusal, check_url, is_public, secret_ok, signature, wait_after};
    pub use receipt::{
        READ_EVENT, READER_CONTRACT, READER_DECLARATION, ReaderProvider, ReaderSettings, ReaderTarget, Reading,
        ReceiptFile, SandboxReading, Unread, digest, parse_reading,
    };
}

mod infrastructure {
    pub mod http_receiver;
    pub mod mappers;
    pub mod postgres_delivery_repository;
    pub mod postgres_endpoint_repository;
    pub mod postgres_reader_repository;
    pub mod receipt_readers;
    pub mod records;
    pub mod registered_outcomes;
    pub mod signed_http;
    pub mod tenant_directory;
    pub mod tenant_journal;
}

use infrastructure::http_receiver::HttpReceiver;
use infrastructure::postgres_delivery_repository::PostgresDeliveryRepository;
use infrastructure::postgres_endpoint_repository::PostgresEndpointRepository;
use infrastructure::postgres_reader_repository::PostgresReaderRepository;
use infrastructure::receipt_readers::ReceiptReaders;
use infrastructure::registered_outcomes::RegisteredOutcomes;
use infrastructure::tenant_directory::TenantDirectory;
use infrastructure::tenant_journal::TenantJournal;

pub use application::commands::{Draft, EndpointCommand, ReaderCommand, SECRET_FIELDS};
pub use application::ports::{Answering, Outcomes, Ports, ReceiptReader};
pub use application::services::{deliver_events, manage_endpoint, read_receipt};
pub use domain::{
    Answer, Delivery, DeliveryStatus, Endpoint, IntegrationRefusal, Outcome, READ_EVENT, READER_CONTRACT,
    READER_DECLARATION, ReaderProvider, ReaderSettings, ReaderTarget, Reading, ReceiptFile, SandboxReading, Signed,
    Silence, Target, Unread, UrlRefusal, check_url, digest, is_public, parse_reading, secret_ok, signature, wait_after,
};
pub use infrastructure::signed_http::SignedHttp;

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
    mod delivery_tests;
    mod endpoint_tests;
    mod policy_tests;
    mod receipt_tests;
    mod repository_tests;
    mod service_tests;
}
