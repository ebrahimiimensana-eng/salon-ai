mod auth;
mod booking;
mod error;
mod profiles;
mod shops;

use axum::{
    http::{header, HeaderValue, Method},
    routing::{delete, get, post},
    Router,
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

pub struct Config {
    pub frontend_url: String,
    pub cookie_secure: bool,
    pub dev_return_link: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub cfg: Arc<Config>,
}

fn env_bool(k: &str, d: bool) -> bool {
    std::env::var(k).map(|v| v == "true" || v == "1").unwrap_or(d)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let cfg = Config {
        frontend_url: std::env::var("FRONTEND_URL").unwrap_or_else(|_| "http://localhost:5173".into()),
        cookie_secure: env_bool("COOKIE_SECURE", false),
        dev_return_link: env_bool("DEV_RETURN_LINK", true),
    };
    let db = PgPoolOptions::new().max_connections(10).connect(&db_url).await.expect("cannot connect to database");
    sqlx::migrate!("./migrations").run(&db).await.expect("migration failed");

    let cors = CorsLayer::new()
        .allow_origin(cfg.frontend_url.parse::<HeaderValue>().expect("bad FRONTEND_URL"))
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::PUT, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE]);

    let state = AppState { db, cfg: Arc::new(cfg) };

    let api = Router::new()
        // auth
        .route("/auth/magic-link/request", post(auth::request_link))
        .route("/auth/magic-link/verify", post(auth::verify))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        // profiles
        .route("/profiles/me", get(profiles::get_me).patch(profiles::update_me).delete(profiles::delete_me))
        .route("/profiles/me/enroll-barber", post(profiles::enroll_barber))
        .route("/profiles/me/barber", axum::routing::patch(profiles::barber_settings))
        .route("/profiles/barbers", get(profiles::list_barbers))
        .route("/profiles/barbers/:slug", get(profiles::public_barber))
        // shops
        .route("/shops", get(shops::list_shops).post(shops::create_shop))
        .route("/shops/mine", get(shops::my_shops))
        .route("/shops/slug/:slug", get(shops::get_shop_by_slug))
        .route("/shops/invitations/me", get(shops::my_invitations))
        .route("/shops/invitations/:inv/accept", post(shops::accept_invitation))
        .route("/shops/invitations/:inv/decline", post(shops::decline_invitation))
        .route("/shops/:id", get(shops::get_shop).patch(shops::update_shop).delete(shops::delete_shop))
        .route("/shops/:id/activate", post(shops::activate))
        .route("/shops/:id/suspend", post(shops::suspend))
        .route("/shops/:id/close", post(shops::close))
        .route("/shops/:id/memberships", get(shops::list_memberships).post(shops::add_membership))
        .route("/shops/:id/memberships/:uid", delete(shops::remove_membership))
        .route("/shops/:id/seats", get(shops::list_seats).post(shops::add_seat))
        .route("/shops/:id/seats/:seat", delete(shops::remove_seat))
        .route("/shops/:id/barbers", get(shops::list_barbers))
        .route("/shops/:id/barbers/ghost", post(shops::add_ghost))
        .route("/shops/:id/barbers/invite", post(shops::invite_barber))
        .route("/shops/:id/barbers/me", delete(shops::leave_shop))
        .route("/shops/:id/barbers/:barber", delete(shops::remove_barber))
        .route("/shops/:id/hours", get(shops::get_hours).put(shops::set_hours))
        // catalog + booking
        .route("/shops/:id/services", get(booking::list_services).post(booking::add_service))
        .route("/shops/:id/services/:sid", delete(booking::remove_service))
        .route("/shops/:id/availability", get(booking::availability))
        .route("/shops/:id/appointments", get(booking::shop_appointments))
        .route("/appointments", post(booking::book))
        .route("/appointments/me", get(booking::my_appointments))
        .route("/appointments/barber/me", get(booking::barber_agenda))
        .route("/appointments/:id/cancel", post(booking::cancel));

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .nest("/api", api)
        .layer(cors)
        .with_state(state);

    let bind = std::env::var("BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&bind).await.expect("cannot bind");
    tracing::info!("API listening on {bind}");
    axum::serve(listener, app).await.unwrap();
}
