//! What the signature provider reports of an offer letter, taken where the employee records ask who
//! else sent one.

use crate::domains::ats::application::services::manage_offers;
use crate::domains::employees::{Applied, OtherSignatures, SignatureReport};
use crate::domains::organization::Answering;
use crate::shared::tenancy::Tenant;

pub struct OfferSignatures;

impl OtherSignatures for OfferSignatures {
    fn receive<'a>(
        &'a self,
        tenant: &'a Tenant,
        reference: &'a str,
        report: SignatureReport,
        reason: Option<String>,
    ) -> Answering<'a, Option<Applied>> {
        let ports = crate::domains::ats::ports();

        Box::pin(async move { manage_offers::reported(&ports, tenant, reference, report, reason).await })
    }
}
