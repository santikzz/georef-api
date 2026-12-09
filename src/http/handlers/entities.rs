use laravel::prelude::*;
use serde_json::Value;

use crate::http::params::QueryParams;
use crate::models::entity::{Entity, Search};

/// the seven lists of the official api: provinces, departments, municipalities, census localities,
/// settlements, localities and streets.
pub async fn index(Params(entity): Params<Entity>, request: Request) -> laravel::Result<Json<Value>> {
    let mut params = QueryParams::of(&request);

    let search = Search {
        ids: params.ids("id", entity.id()),
        name: params.text("nombre"),
        exact: params.flag("exacto"),
        category: (entity == Entity::Calles).then(|| params.text("categoria")).flatten(),
        parents: entity
            .parents()
            .iter()
            .filter_map(|parent| params.parent(parent))
            .collect(),
        order: params.order(),
    };
    let shape = params.shape(entity.fields());
    let (limit, offset) = params.page(entity.default_max());
    let sent = params.finish()?;

    let (items, total) = entity.list(&search, limit, offset).await?;

    Ok(Json(shape.list(entity.key(), &items, total, offset, sent)))
}
