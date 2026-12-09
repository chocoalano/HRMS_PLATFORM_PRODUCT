use laravel::inertia::{self, Page, props};

use crate::http::workspace::Workspace;

pub async fn show(workspace: Workspace) -> Page {
    inertia::render(
        "Dashboard",
        props! {
            tenant => props! {
                name => workspace.tenant.name,
                slug => workspace.tenant.slug,
            },
        },
    )
}
