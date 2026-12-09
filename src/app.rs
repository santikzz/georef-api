use laravel::Application;
use laravel::auth::Authenticate;
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use serde_json::json;

use crate::http::guards::ApiTokens;
use crate::http::middleware::throttle_tokens;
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
        .with_middleware(|middleware, _| {
            middleware.api(|api| {
                api.append(Authenticate::via::<ApiTokens>());
                api.append(throttle_tokens);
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
