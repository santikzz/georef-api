use laravel::Application;
use laravel::auth::Authenticate;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::config::api::Api;
use crate::http::guards::ApiTokens;
use crate::http::params::InvalidParams;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, _| {
            routing.api(routes::api::routes).health("/up");
        })
        .with_middleware(|middleware, config| {
            let limit = config.section::<Api>().rate_limit_per_minute.max(1);

            // the throttle runs after the guard, so it counts each token and not each ip
            middleware.api(|api| {
                api.append(Authenticate::via::<ApiTokens>());
                api.append(Throttle::per_minute(limit));
            });
        })
        .with_errors(|errors, _| {
            // the official api answers a bad parameter with a list under `errores`
            errors.render(|error: &InvalidParams, _, status| {
                Some((status, Json(json!({ "errores": error.0 }))).into_response())
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
