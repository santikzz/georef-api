use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::http::params::QueryParams;

/// the data that the service holds: the last import of each dataset, and whether an import runs now.
pub async fn show(request: Request) -> laravel::Result<Json<Value>> {
    QueryParams::of(&request).finish()?;

    let imports = db::query!(
        "SELECT DISTINCT ON (dataset) dataset, version, loaded_rows, finished_at
         FROM imports
         WHERE status = 'done'
         ORDER BY dataset, id DESC"
    )
    .select_as::<(String, Option<String>, Option<i32>, Option<Timestamp>)>()
    .await?;

    // the import command reads a `running` row of more than 6 hours as a run that died
    let since = laravel::now().minus(6.hours()).timestamp();
    let running = db::query!("SELECT count(*) FROM imports WHERE status = 'running' AND started_at > {since}")
        .scalar::<i64>()
        .await?;

    let datasets: Vec<Value> = imports
        .into_iter()
        .map(|(dataset, version, rows, finished_at)| {
            json!({ "dataset": dataset, "version": version, "registros": rows, "finalizado": finished_at })
        })
        .collect();

    Ok(Json(json!({
        "datasets": datasets,
        "importacion_en_curso": running.is_some_and(|count| count > 0),
    })))
}
