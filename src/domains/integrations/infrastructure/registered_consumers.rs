//! The consumers the application registered in the container.

use std::sync::Arc;

use crate::domains::integrations::application::ports::{Consumers, InboundConsumer, InboundConsumers};

pub struct RegisteredConsumers;

impl Consumers for RegisteredConsumers {
    async fn all(&self) -> laravel::Result<Vec<Arc<dyn InboundConsumer>>> {
        Ok(laravel::resolve::<InboundConsumers>().await?.0.clone())
    }
}
