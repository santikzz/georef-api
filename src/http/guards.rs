use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::models::ApiToken;

/// authenticates a request by the token in its `Authorization: Bearer` header.
#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = ApiToken;

    async fn user(&self, request: &Request) -> laravel::Result<Option<ApiToken>> {
        let Some(plaintext) = request.bearer_token() else {
            return Ok(None);
        };

        let Some(token) = ApiToken::find_active(plaintext).await? else {
            return Ok(None);
        };

        token.mark_used().await?;

        Ok(Some(token))
    }
}
