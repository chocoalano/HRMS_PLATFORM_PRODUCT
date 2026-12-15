use laravel::context;
use laravel::http::{Next, Request, Response, middleware};
use laravel::str;

pub const CORRELATION_HEADER: &str = "x-correlation-id";
const KEY: &str = "correlation_id";
const CAUSE: &str = "causation_id";
const LONGEST: usize = 64;

/// The id of what is being done now: the request's, or the one a job was queued with. Work that has
/// none yet is given one.
pub fn correlation_id() -> String {
    if let Some(id) = context::get::<String>(KEY) {
        return id;
    }
    let id = str::uuid().to_string();
    context::add(KEY, id.clone());

    id
}

/// The id of the one request behind what is being done, which no caller chooses. Work queued by a
/// request inherits it; `None` outside of any request.
pub fn causation_id() -> Option<String> {
    context::get::<String>(CAUSE)
}

/// Takes up the id that work queued earlier was carrying.
pub fn resume_correlation(id: &str) {
    context::add(KEY, id.to_owned());
}

/// Gives every request its id, the caller's own when it is a plain token, and says it on the answer.
/// Log lines written during the request carry it too.
#[middleware]
pub async fn correlate(request: Request, next: Next) -> Response {
    let id = request
        .header(CORRELATION_HEADER)
        .filter(|id| is_plain_token(id))
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| str::uuid().to_string());
    context::add(KEY, id.clone());
    context::add(CAUSE, str::uuid().to_string());

    next.run(request).await.with_header(CORRELATION_HEADER, id)
}

/// It is written to logs and rows, so nothing that could break out of either is taken.
fn is_plain_token(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= LONGEST
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}
