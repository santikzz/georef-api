use laravel::prelude::*;
use serde_json::Value;

use crate::http::params::QueryParams;
use crate::models::location;

/// the province, department, municipality and census locality that contain a point, and the nearest street.
pub async fn show(request: Request) -> laravel::Result<Json<Value>> {
    let mut params = QueryParams::of(&request);

    let lat = params.required("lat", |params| params.number("lat", 90.0));
    let lon = params.required("lon", |params| params.number("lon", 180.0));
    let shape = params.shape(location::FIELDS);
    let sent = params.finish()?;

    // `finish` fails when a coordinate is missing
    let (lat, lon) = lat.zip(lon).or_abort(400)?;

    let place = location::at(lat, lon).await?;

    Ok(Json(shape.one("ubicacion", &place, sent)))
}
