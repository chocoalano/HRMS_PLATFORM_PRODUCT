use laravel::http::client;
use serde_json::Value;
use sso_sas::SsoConfig;

use crate::domains::employees::application::ports::{Answer, AppAccess};
use crate::shared::events::{CORRELATION_HEADER, correlation_id};
use crate::shared::tenancy::Tenant;

pub struct SsoAppAccess;

impl AppAccess for SsoAppAccess {
    async fn call(
        &self,
        tenant: &Tenant,
        path: &str,
        body: &Value,
        idempotency_key: Option<&str>,
    ) -> laravel::Result<Answer> {
        let config = laravel::config::config();
        let sso = config.section::<SsoConfig>();
        let mut request = client::post(format!("{}/api/tenants/{}/{path}", sso.base(), tenant.sso_tenant_id))
            .basic_auth(&sso.client_id, &sso.client_secret)
            .header(CORRELATION_HEADER, correlation_id());
        if let Some(key) = idempotency_key {
            request = request.header("idempotency-key", key);
        }
        let response = request.json(body).await?;

        let status = response.status().as_u16();
        if response.successful() {
            return Ok(Answer::Accepted(response.json()?));
        }
        let answer: Value = response.json().unwrap_or_default();

        Ok(Answer::Refused {
            status,
            code: answer["error"].as_str().unwrap_or_default().to_owned(),
            message: answer["message"]
                .as_str()
                .unwrap_or("Permintaan ditolak platform.")
                .to_owned(),
        })
    }
}
