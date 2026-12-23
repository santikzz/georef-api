use laravel::db;
use serde_json::{Value, json};

use super::entity::FieldSets;

/// the fields of the official api, and two that it does not have: `localidad_censal` and `calle_cercana`.
pub const FIELDS: FieldSets = FieldSets {
    basic: &["provincia.id", "provincia.nombre", "lat", "lon"],
    standard: &[
        "departamento.id",
        "departamento.nombre",
        "municipio.id",
        "municipio.nombre",
        "gobierno_local.id",
        "gobierno_local.nombre",
        "localidad_censal",
        "calle_cercana",
    ],
    complete: &[
        "provincia.fuente",
        "departamento.fuente",
        "municipio.fuente",
        "gobierno_local.fuente",
    ],
};

/// a street is near a point when one of its blocks is at this distance or less.
const NEAR_METERS: f64 = 200.0;

/// the places that contain a point, in the `ubicacion` shape of the official api.
pub async fn at(lat: f64, lon: f64) -> laravel::Result<Value> {
    // the province comes from the department: a search in the province polygons is slow
    let places = db::query!(
        "SELECT DISTINCT ON (place.kind)
                place.kind, place.id, place.name, place.doc->>'fuente',
                province.id, province.name, province.doc->>'fuente'
         FROM places place
         LEFT JOIN places province ON province.kind = 'provincias' AND province.id = place.province_id
         WHERE place.kind IN ('departamentos', 'gobiernos_locales', 'localidades_censales')
           AND place.retired_at IS NULL
           AND ST_Contains(place.geom, ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326))
         ORDER BY place.kind, place.id"
    )
    .select_as::<Place>()
    .await?;

    let of_kind = |kind: &str| places.iter().find(|place| place.0 == kind);
    let named = |place: Option<&Place>| {
        json!({
            "id": place.map(|place| &place.1),
            "nombre": place.map(|place| &place.2),
            "fuente": place.and_then(|place| place.3.as_ref()),
        })
    };

    let department = of_kind("departamentos");

    Ok(json!({
        "lat": lat,
        "lon": lon,
        "provincia": {
            "id": department.and_then(|place| place.4.as_ref()),
            "nombre": department.and_then(|place| place.5.as_ref()),
            "fuente": department.and_then(|place| place.6.as_ref()),
        },
        "departamento": named(department),
        // the first official api says `municipio`, the live one says `gobierno_local`
        "municipio": named(of_kind("gobiernos_locales")),
        "gobierno_local": named(of_kind("gobiernos_locales")),
        "localidad_censal": of_kind("localidades_censales").map(|place| json!({ "id": place.1, "nombre": place.2 })),
        "calle_cercana": nearest_street(lat, lon).await?,
    }))
}

type Place = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// the street of the nearest block, or `None` when no block is near. the index gives the nearest blocks in
/// degrees, then the distance in meters picks one of them.
async fn nearest_street(lat: f64, lon: f64) -> laravel::Result<Option<Value>> {
    let street = db::query!(
        "SELECT street.id, street.name, nearest.meters
         FROM (
             SELECT street_id,
                    ST_Distance(geom::geography, ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326)::geography) AS meters
             FROM blocks
             ORDER BY geom <-> ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326)
             LIMIT 8
         ) nearest
         JOIN streets street ON street.id = nearest.street_id
         WHERE nearest.meters <= {NEAR_METERS}
         ORDER BY nearest.meters
         LIMIT 1"
    )
    .select_one_as::<(String, String, f64)>()
    .await?;

    Ok(street
        .map(|(id, name, meters)| json!({ "id": id, "nombre": name, "distancia": (meters * 10.0).round() / 10.0 })))
}
