use laravel::prelude::*;
use serde_json::Value;

use crate::http::params::QueryParams;
use crate::models::address::{self, Address};
use crate::models::entity::{Entity, Search};

/// the places of an address: "street number", or "street y street" for a corner.
pub async fn index(request: Request) -> laravel::Result<Json<Value>> {
    let mut params = QueryParams::of(&request);

    let address = params
        .required("direccion", |params| params.text("direccion"))
        .map(|text| Address::parse(&text));
    let streets = Search {
        exact: params.flag("exacto"),
        parents: Entity::Calles
            .parents()
            .iter()
            .filter_map(|parent| params.parent(parent))
            .collect(),
        order: params.order(),
        ..Search::default()
    };
    let shape = params.shape(address::FIELDS);
    let (limit, offset) = params.page(10);

    if let Some(address) = &address {
        params.show("direccion", address.as_ref().map_or(Value::Null, Address::to_json));
    }
    let sent = params.finish()?;

    // an address that has no street name gives no results, as in the official api
    let (items, total) = match address.flatten() {
        Some(address) => address.locate(&streets, limit, offset).await?,
        None => (Vec::new(), 0),
    };

    Ok(Json(shape.list("direcciones", &items, total, offset, sent)))
}
