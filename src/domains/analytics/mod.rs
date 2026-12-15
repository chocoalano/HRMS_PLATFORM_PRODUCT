//! Analytics: dashboards and reports.

pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

mod application {
    pub mod commands;
    pub mod ports;

    pub mod services {
        pub mod get_started;
    }
}

mod domain {
    pub mod errors;
    pub mod policies;
    pub mod repositories;
}

mod infrastructure {
    pub mod mappers;
}

#[cfg(test)]
mod tests {
    mod dashboard_tests;
    mod repository_tests;
    mod service_tests;
}
