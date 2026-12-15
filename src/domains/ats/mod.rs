//! Recruitment and onboarding: requisitions, candidates, offers and first tasks. Not built yet: the layers are in place and empty.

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

    pub mod services {}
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
    mod repository_tests;
    mod service_tests;
}
