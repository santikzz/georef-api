use laravel::auth::Auth;
use laravel::http::middleware::Throttle;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::api::Api;
use crate::models::ApiToken;

/// the rate limit of the token: its own limit, else the default. 0 means no limit.
/// it runs after the token guard, so the counter belongs to the token and not to the ip.
#[middleware]
pub async fn throttle_tokens(auth: Auth<ApiToken>, request: Request, next: Next) -> laravel::Result<Response> {
    let default = laravel::config().section::<Api>().rate_limit_per_minute;
    let token = auth.user().await?;

    let limit = token
        .and_then(|token| token.rate_limit_per_minute)
        .map_or(default, |limit| u32::try_from(limit).unwrap_or(0));

    if limit == 0 {
        return Ok(next.run(request).await);
    }

    Throttle::per_minute(limit).handle(request, next).await
}
