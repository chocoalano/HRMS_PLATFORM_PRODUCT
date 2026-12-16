//! Earned wage access: what a tenant has switched on and on what terms, what each employee agreed
//! to, and every withdrawal with where it stands and how it is taken back. Off until a person who
//! may declares that the company holds the licence and the provider agreement. The provider's
//! secret is sealed with the application's key and never read back to a page.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("earned_wage_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.boolean("enabled").default(false);
            table.string("provider").length(12).default("sandbox");
            table.string("provider_url").length(500).nullable();
            table.text("provider_secret").nullable();
            table.string("sandbox_outcome").length(10).default("paid");
            table.integer("percent_cap").default(50);
            table.big_integer("min_amount").default(100_000);
            table.big_integer("max_amount").default(2_000_000);
            table.integer("max_per_period").default(2);
            table.integer("min_service_months").default(1);
            table.string("fee_kind").length(8).default("none");
            table.big_integer("fee_value").default(0);
            table.string("fee_bearer").length(8).default("employee");
            table.text("terms_text").default("");
            table.integer("terms_version").default(1);
            table.string("declared_by_sub").nullable();
            table.timestamp("declared_at").nullable();
            table.string("declaration_version").length(40).nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("earned_wage_consents", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.integer("terms_version");
            table.string("accepted_by_sub");
            table.timestamp("accepted_at");
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "terms_version"]);
        })
        .await?;
    tx.schema()
        .create("earned_wage_withdrawals", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("period").length(7);
            table.date("requested_on");
            table.big_integer("amount");
            table.big_integer("fee");
            table.string("fee_bearer").length(8);
            table.string("status").length(10);
            table.string("repayment").length(10).default("open");
            table.big_integer("cutoff_id").nullable();
            table.string("reference").length(36);
            table.string("client_key").length(64);
            table.string("provider").length(12);
            table.string("provider_reference").length(100).nullable();
            table.integer("attempts").default(0);
            table.string("last_error").length(200).nullable();
            table.integer("terms_version");
            table.string("requested_by_sub");
            table.timestamp("settled_at").nullable();
            table.timestamp("closed_at").nullable();
            table.string("closed_by_sub").nullable();
            table.string("note").length(500).nullable();
            table.timestamps();

            table.unique(["tenant_id", "reference"]);
            table.unique(["tenant_id", "employee_id", "client_key"]);
            table.index(["tenant_id", "employee_id", "status"]);
            table.index(["tenant_id", "repayment", "period"]);
        })
        .await
}
