//! Letters for signature of other parts of the application, as whoever it registered takes them.

use crate::domains::employees::application::ports::OtherSignatures;
use crate::domains::employees::domain::{Applied, SignatureReport};
use crate::domains::organization::Answering;
use crate::shared::tenancy::Tenant;

pub struct RegisteredSignatures;

impl OtherSignatures for RegisteredSignatures {
    fn receive<'a>(
        &'a self,
        tenant: &'a Tenant,
        reference: &'a str,
        report: SignatureReport,
        reason: Option<String>,
    ) -> Answering<'a, Option<Applied>> {
        Box::pin(async move {
            let registered = laravel::resolve::<dyn OtherSignatures>().await?;
            registered.receive(tenant, reference, report, reason).await
        })
    }
}
