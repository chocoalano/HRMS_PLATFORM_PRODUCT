//! Earned wage's unattended work, one tenant after another: what waited too long for the provider's
//! answer is taken up. One tenant that can't be reached doesn't stop the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::earned_wage::application::ports::{Directory, Ports};
use crate::domains::earned_wage::application::services::request_withdrawal::{self, Reconciled};
use crate::domains::earned_wage::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("earned_wage:reconcile").every_five_minutes();
}

/// Sends a withdrawal that was never handed over, and asks the provider after one that did not
/// answer. A provider that does not know it is asked again later, never told a second time.
#[command("earned_wage:reconcile")]
async fn reconcile(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut total, mut failed) = (Reconciled::default(), false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || request_withdrawal::reconcile(&ports, &tenant).await).await {
            Ok(done) => {
                total.paid += done.paid;
                total.failed += done.failed;
                total.unknown += done.unknown;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "earned wage not reconciled: {error}");
            }
        }
    }
    console.line(format!(
        "{} dibayar, {} gagal, {} belum diketahui.",
        total.paid, total.failed, total.unknown
    ));

    Ok(u8::from(failed))
}
