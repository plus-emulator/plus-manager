use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::proxies::Proxies;
use crate::http::middleware::{HandleInertiaRequests, redirect_to_page, send_content_security_policy};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_errors(|errors, _| {
            errors.dont_flash(["code"]);
        })
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            middleware.trust_proxies(&config.section::<Proxies>().trusted);
            middleware.append(send_content_security_policy);
            middleware.append(redirect_to_page);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
