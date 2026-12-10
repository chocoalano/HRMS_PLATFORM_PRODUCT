use laravel::db;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::json;

use crate::actions::access::permission;
use crate::actions::{audit, linking};
use crate::http::handlers::employees::find;
use crate::http::workspace::Workspace;

const UNAVAILABLE: &str = "Akun yang dipilih tidak tersedia untuk ditautkan.";
const ALREADY_LINKED: &str = "Karyawan ini sudah tertaut ke akun. Lepas akun lebih dulu.";

/// The account HR picks for an employee, and the tenant the page was opened for.
#[laravel::input]
pub struct Linking {
    #[validate(
        required.message("Pilih akun yang akan ditautkan."),
        invalid = "Akun yang dipilih tidak valid.",
        label = "Akun"
    )]
    user_id: u64,
}

impl ValidatesRequest for Linking {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// The request that takes the account off an employee. It carries nothing but the tenant.
#[laravel::input]
pub struct Unlinking {}

impl ValidatesRequest for Unlinking {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

pub async fn update(
    workspace: Workspace,
    Params(id): Params<u64>,
    Valid(form): Valid<Linking>,
) -> laravel::Result<Redirect> {
    let mut employee = find(&workspace, id).await?;
    if employee.user_id.is_some() {
        invalid!(user_id => ALREADY_LINKED);
    }
    // Everyone this refuses gets the same answer, so it never says who exists in another tenant.
    let Some(account) = linking::available(workspace.tenant.id, form.user_id).await? else {
        invalid!(user_id => UNAVAILABLE);
    };

    let linked = db::transaction(async |_| {
        // Someone linked the employee in the meantime.
        if !linking::link(&mut employee, &account).await? {
            invalid!(user_id => ALREADY_LINKED);
        }

        audit::record(
            &workspace.tenant,
            Some(&workspace.user),
            "employee.account_linked",
            &employee.employee_number,
            json!({ "user_id": account.id }),
        )
        .await
    })
    .await;
    match linked {
        Ok(()) => {}
        // Someone linked the account to another employee in the meantime.
        Err(error) if db::is_unique_violation(&error) => invalid!(user_id => UNAVAILABLE),
        Err(error) => return Err(error),
    }
    inertia::flash("toast", "Akun ditautkan.")?;

    Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
}

pub async fn destroy(
    workspace: Workspace,
    Params(id): Params<u64>,
    Valid(_): Valid<Unlinking>,
) -> laravel::Result<Redirect> {
    let mut employee = find(&workspace, id).await?;

    if let Some(user_id) = employee.user_id {
        let unlinked = db::transaction(async |_| {
            // Someone changed the link in the meantime; theirs stays and nothing happened here.
            if !linking::unlink(&mut employee).await? {
                return Ok(false);
            }

            audit::record(
                &workspace.tenant,
                Some(&workspace.user),
                "employee.account_unlinked",
                &employee.employee_number,
                json!({ "user_id": user_id }),
            )
            .await?;

            Ok(true)
        })
        .await?;
        if unlinked {
            inertia::flash("toast", "Akun dilepas.")?;
        }
    }

    Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
}
