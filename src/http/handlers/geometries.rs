use laravel::prelude::*;
use serde_json::Value;

use crate::http::params::QueryParams;
use crate::models::entity::Entity;

/// the geometry of one place or street as a GeoJSON feature. `completa` gives the full geometry of a polygon
/// in place of its outline.
pub async fn show(Params((entity, id)): Params<(Entity, String)>, request: Request) -> laravel::Result<Json<Value>> {
    let mut params = QueryParams::of(&request);
    let full = params.flag("completa");
    params.finish()?;

    let feature = entity.feature(&id, full).await?.or_abort(404)?;

    Ok(Json(feature))
}
