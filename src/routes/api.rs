use laravel::prelude::*;

use crate::http::handlers::{addresses, entities, geometries, locations, status};

/// every route needs an api token: `src/app.rs` puts the guard in the `api` middleware group.
pub fn routes(route: &mut Router) {
    route.get("/direcciones", addresses::index);
    route.get("/ubicacion", locations::show);
    route.get("/estado", status::show);

    // provincias, departamentos, municipios (or gobiernos-locales), localidades-censales, asentamientos,
    // localidades and calles
    route.get("/{entity}", entities::index);
    route.get("/{entity}/{id}/geometria", geometries::show);
}
