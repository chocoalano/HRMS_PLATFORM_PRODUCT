//! Providers: the sandbox, which answers by itself and moves no money, and `http_v1`, the company's
//! own provider called on the contract in the task's README, signed and under the withdrawal's
//! reference. Whatever the provider says, only a fixed phrase is kept of it.

use serde_json::json;

use crate::domains::earned_wage::application::ports::Provider;
use crate::domains::earned_wage::domain::provider::{
    DISBURSE_EVENT, ERROR_FORBIDDEN, ERROR_SANDBOX, ERROR_SETUP, ERROR_TIMED_OUT, ERROR_UNREACHABLE, PROVIDER_CONTRACT,
    STATUS_EVENT, parse_checked, parse_disbursed,
};
use crate::domains::earned_wage::domain::{Checked, Disbursed, Disbursement, ProviderKind, ProviderTarget, Sandbox};
use crate::domains::integrations::{Signed, SignedHttp, Silence};
use crate::shared::events::correlation_id;

pub struct Providers {
    pub strict: bool,
}

impl Providers {
    /// The call, signed with the provider's secret. `None` when the provider is not set up to be called.
    async fn call(
        &self,
        target: &ProviderTarget,
        event: &str,
        key: &str,
        body: &str,
    ) -> Result<crate::domains::integrations::Answer, Silence> {
        let (Some(url), Some(secret)) = (&target.url, &target.secret) else {
            return Err(Silence::Unreachable);
        };
        let correlation = correlation_id();

        SignedHttp { strict: self.strict }
            .post(&Signed {
                url,
                secret,
                event,
                key,
                body,
                correlation_id: Some(&correlation),
            })
            .await
    }
}

impl Provider for Providers {
    async fn create(&self, target: &ProviderTarget, request: &Disbursement) -> Disbursed {
        if target.kind == ProviderKind::Sandbox {
            return match target.sandbox {
                Sandbox::Paid => Disbursed::Paid {
                    provider_reference: Some(format!("sandbox-{}", request.reference)),
                },
                Sandbox::Failed => Disbursed::Failed(ERROR_SANDBOX),
                Sandbox::Unknown => Disbursed::Unknown(ERROR_TIMED_OUT),
            };
        }
        if target.url.is_none() || target.secret.is_none() {
            return Disbursed::Failed(ERROR_SETUP);
        }
        let body = json!({
            "contract": PROVIDER_CONTRACT,
            "action": "create",
            "reference": request.reference,
            "amount": request.amount,
            "currency": "IDR",
            "employee": { "number": request.employee_number, "name": request.employee_name },
        })
        .to_string();

        match self.call(target, DISBURSE_EVENT, &request.reference, &body).await {
            Ok(answer) => parse_disbursed(answer.status, &answer.body),
            Err(Silence::Forbidden) => Disbursed::Failed(ERROR_FORBIDDEN),
            Err(Silence::TimedOut) => Disbursed::Unknown(ERROR_TIMED_OUT),
            Err(Silence::Unreachable) => Disbursed::Unknown(ERROR_UNREACHABLE),
        }
    }

    async fn status(&self, target: &ProviderTarget, reference: &str) -> Checked {
        if target.kind == ProviderKind::Sandbox {
            return match target.sandbox {
                Sandbox::Paid => Checked::Paid {
                    provider_reference: Some(format!("sandbox-{reference}")),
                },
                Sandbox::Failed => Checked::Failed(ERROR_SANDBOX),
                Sandbox::Unknown => Checked::Pending,
            };
        }
        if target.url.is_none() || target.secret.is_none() {
            return Checked::Unknown(ERROR_SETUP);
        }
        let body = json!({
            "contract": PROVIDER_CONTRACT,
            "action": "status",
            "reference": reference,
        })
        .to_string();

        match self.call(target, STATUS_EVENT, reference, &body).await {
            Ok(answer) => parse_checked(answer.status, &answer.body),
            Err(Silence::Forbidden) => Checked::Unknown(ERROR_FORBIDDEN),
            Err(Silence::TimedOut) => Checked::Unknown(ERROR_TIMED_OUT),
            Err(Silence::Unreachable) => Checked::Unknown(ERROR_UNREACHABLE),
        }
    }
}
