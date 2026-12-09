use laravel::auth::Authenticatable;
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::prelude::*;
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

/// a client of the api. the database keeps only the sha-256 hash of its token.
#[derive(Clone, Debug, db::FromRow)]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl ApiToken {
    /// stores a new token and returns it with its plaintext. the plaintext cannot be read again.
    pub async fn create(name: &str) -> laravel::Result<(Self, String)> {
        let plaintext = format!("grf_{}", laravel::str::random(40));
        let hash = hash(&plaintext);
        let now = laravel::now().timestamp();

        let token = db::query!(
            "INSERT INTO api_tokens (name, token_hash, created_at, updated_at)
             VALUES ({name}, {hash}, {now}, {now})
             RETURNING id, name, last_used_at, revoked_at, created_at"
        )
        .insert_returning_as()
        .await?
        .expect("an insert with a returning clause gives the row");

        Ok((token, plaintext))
    }

    pub async fn all() -> laravel::Result<Vec<Self>> {
        db::query!("SELECT id, name, last_used_at, revoked_at, created_at FROM api_tokens ORDER BY id")
            .select_as()
            .await
    }

    /// the token with this plaintext, unless it is unknown or revoked.
    pub async fn find_active(plaintext: &str) -> laravel::Result<Option<Self>> {
        let hash = hash(plaintext);

        db::query!(
            "SELECT id, name, last_used_at, revoked_at, created_at
             FROM api_tokens
             WHERE token_hash = {hash} AND revoked_at IS NULL"
        )
        .select_one_as()
        .await
    }

    /// returns false when the token does not exist or is already revoked.
    pub async fn revoke(id: i64) -> laravel::Result<bool> {
        let now = laravel::now().timestamp();

        let revoked = db::query!(
            "UPDATE api_tokens SET revoked_at = {now}, updated_at = {now}
             WHERE id = {id} AND revoked_at IS NULL"
        )
        .update()
        .await?;

        Ok(revoked > 0)
    }

    /// records the use at most once per hour, so a request does not cost a write.
    pub async fn mark_used(&self) -> laravel::Result<()> {
        if self.last_used_at.is_some_and(|at| at.plus(1.hour()).is_future()) {
            return Ok(());
        }

        let (id, now) = (self.id, laravel::now().timestamp());

        db::query!("UPDATE api_tokens SET last_used_at = {now} WHERE id = {id}")
            .update()
            .await?;

        Ok(())
    }
}

impl Authenticatable for ApiToken {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

fn hash(plaintext: &str) -> String {
    hex::encode(Sha256::digest(plaintext))
}
