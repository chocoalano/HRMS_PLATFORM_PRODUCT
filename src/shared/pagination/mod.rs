//! What a paged list is asked with.

#[laravel::query]
pub struct Paging {
    #[validate(min_value(1))]
    pub page: Option<u32>,
}
