use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("api_tokens", |table| {
            // null: the token does not expire
            table.timestamp("expires_at").nullable();
            // null: the default of GEOREF_RATE_LIMIT_PER_MINUTE. 0: no limit
            table.integer("rate_limit_per_minute").nullable();
        })
        .await
}
