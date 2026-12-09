use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::ApiToken;

/// Create an API token and print it once.
#[command("token:create")]
pub async fn create_token(
    /// The name of the client that uses the token.
    name: String,
    /// Days until the token expires. Without it the token does not expire.
    #[arg(long)]
    days: Option<u32>,
    /// Requests per minute for this token, 0 for no limit. Without it the token gets GEOREF_RATE_LIMIT_PER_MINUTE.
    #[arg(long)]
    limit: Option<u32>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let name = name.trim();

    if name.is_empty() || name.chars().count() > 255 {
        console.error("The name must have 1 to 255 characters.");

        return Ok(1);
    }

    if days == Some(0) {
        console.error("--days must be 1 or more. Leave it out for a token that does not expire.");

        return Ok(1);
    }

    let (token, plaintext) = ApiToken::create(name, days, limit).await?;

    console.line(plaintext);
    console.success(format!(
        "Token {} created for `{}`. Store it now: it is not shown again.",
        token.id, token.name
    ));

    Ok(0)
}

/// List the API tokens.
#[command("token:list")]
pub async fn list_tokens(console: &mut Console) -> laravel::Result<()> {
    let tokens = ApiToken::all().await?;

    console.table(
        [
            "ID",
            "Name",
            "Limit / min",
            "Expires",
            "Created",
            "Last used",
            "Revoked",
        ],
        tokens.iter().map(|token| {
            [
                token.id.to_string(),
                token.name.clone(),
                limit(token.rate_limit_per_minute),
                token
                    .expires_at
                    .map_or_else(|| "never".to_owned(), |at| minute(Some(at))),
                minute(Some(token.created_at)),
                minute(token.last_used_at),
                minute(token.revoked_at),
            ]
        }),
    );

    Ok(())
}

/// Revoke an API token.
#[command("token:revoke")]
pub async fn revoke_token(
    /// The ID of the token, as `token:list` shows it.
    id: i64,
    console: &mut Console,
) -> laravel::Result<u8> {
    if !ApiToken::revoke(id).await? {
        console.error(format!("Token {id} does not exist or is already revoked."));

        return Ok(1);
    }

    console.success(format!("Token {id} revoked."));

    Ok(0)
}

fn limit(limit: Option<i32>) -> String {
    match limit {
        None => "default".to_owned(),
        Some(0) => "none".to_owned(),
        Some(limit) => limit.to_string(),
    }
}

fn minute(at: Option<Timestamp>) -> String {
    at.map_or_else(|| "-".to_owned(), |at| at.format("%Y-%m-%d %H:%M UTC"))
}
