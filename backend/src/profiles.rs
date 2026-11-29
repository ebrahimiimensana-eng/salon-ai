use crate::{auth::AuthUser, error::*, AppState};
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    id: Uuid,
    user_id: Uuid,
    display_name: String,
    bio: Option<String>,
    photo_url: Option<String>,
    slug: String,
    phone_number: Option<String>,
    timezone: Option<String>,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarberDetails {
    profile_id: Uuid,
    experience_years: Option<i32>,
    license_number: Option<String>,
    accepting_new_clients: bool,
    specialties: Vec<String>,
    visibility: String,
}

const PROFILE_COLS: &str = "id, user_id, display_name, bio, photo_url, slug, phone_number, timezone";
const BARBER_COLS: &str =
    "profile_id, experience_years, license_number, accepting_new_clients, specialties, visibility";

async fn load(db: &PgPool, uid: Uuid) -> R<Value> {
    let p: Profile = sqlx::query_as(&format!("SELECT {PROFILE_COLS} FROM profiles WHERE user_id = $1"))
        .bind(uid)
        .fetch_one(db)
        .await?;
    let b: Option<BarberDetails> = sqlx::query_as(&format!("SELECT {BARBER_COLS} FROM barber_details WHERE profile_id = $1"))
        .bind(p.id)
        .fetch_optional(db)
        .await?;
    Ok(json!({ "profile": p, "barber": b }))
}

pub async fn get_me(State(s): State<AppState>, AuthUser(uid): AuthUser) -> R<Json<Value>> {
    Ok(Json(load(&s.db, uid).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileUpdate {
    display_name: Option<String>,
    bio: Option<String>,
    phone_number: Option<String>,
    timezone: Option<String>,
}

pub async fn update_me(State(s): State<AppState>, AuthUser(uid): AuthUser, Json(b): Json<ProfileUpdate>) -> R<Json<Value>> {
    if let Some(n) = &b.display_name {
        if n.trim().is_empty() || n.len() > 255 {
            return bad("Display name must be 1-255 characters");
        }
    }
    if b.bio.as_ref().map_or(false, |x| x.len() > 5000) {
        return bad("Bio is too long");
    }
    sqlx::query(
        "UPDATE profiles SET display_name = COALESCE($2, display_name), bio = COALESCE($3, bio),
         phone_number = COALESCE($4, phone_number), timezone = COALESCE($5, timezone), updated_at = now()
         WHERE user_id = $1",
    )
    .bind(uid)
    .bind(b.display_name.map(|x| x.trim().to_string()))
    .bind(b.bio)
    .bind(b.phone_number)
    .bind(b.timezone)
    .execute(&s.db)
    .await?;
    Ok(Json(load(&s.db, uid).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Enroll {
    specialties: Option<Vec<String>>,
    experience_years: Option<i32>,
    license_number: Option<String>,
}

pub async fn enroll_barber(State(s): State<AppState>, AuthUser(uid): AuthUser, Json(b): Json<Enroll>) -> R<Json<Value>> {
    if b.experience_years.map_or(false, |y| !(0..=100).contains(&y)) {
        return bad("Experience must be between 0 and 100 years");
    }
    let pid: Uuid = sqlx::query_scalar("SELECT id FROM profiles WHERE user_id = $1").bind(uid).fetch_one(&s.db).await?;
    let spec: Vec<String> = b.specialties.unwrap_or_default().into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).take(20).collect();
    sqlx::query(
        "INSERT INTO barber_details (profile_id, experience_years, license_number, specialties)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (profile_id) DO UPDATE SET experience_years = EXCLUDED.experience_years,
           license_number = EXCLUDED.license_number, specialties = EXCLUDED.specialties, updated_at = now()",
    )
    .bind(pid)
    .bind(b.experience_years)
    .bind(b.license_number)
    .bind(&spec)
    .execute(&s.db)
    .await?;
    Ok(Json(load(&s.db, uid).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarberSettings {
    visibility: Option<String>,
    accepting_new_clients: Option<bool>,
}

pub async fn barber_settings(State(s): State<AppState>, AuthUser(uid): AuthUser, Json(b): Json<BarberSettings>) -> R<Json<Value>> {
    if let Some(v) = &b.visibility {
        if !["DRAFT", "LISTED", "UNLISTED"].contains(&v.as_str()) {
            return bad("Invalid visibility");
        }
    }
    let n = sqlx::query(
        "UPDATE barber_details SET visibility = COALESCE($2, visibility),
         accepting_new_clients = COALESCE($3, accepting_new_clients), updated_at = now()
         WHERE profile_id = (SELECT id FROM profiles WHERE user_id = $1)",
    )
    .bind(uid)
    .bind(b.visibility)
    .bind(b.accepting_new_clients)
    .execute(&s.db)
    .await?
    .rows_affected();
    if n == 0 {
        return bad("Enroll as a barber first");
    }
    Ok(Json(load(&s.db, uid).await?))
}

pub async fn delete_me(State(s): State<AppState>, AuthUser(uid): AuthUser) -> R<impl IntoResponse> {
    let mut tx = s.db.begin().await?;
    let short = uid.simple().to_string()[..8].to_string();
    sqlx::query("UPDATE users SET email = $2, name = 'Deleted user', is_deleted = true, deleted_at = now(), updated_at = now() WHERE id = $1")
        .bind(uid)
        .bind(format!("deleted-{}@deleted.invalid", uid.simple()))
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE profiles SET display_name = 'Deleted user', bio = NULL, phone_number = NULL, photo_url = NULL, slug = $2, updated_at = now() WHERE user_id = $1")
        .bind(uid)
        .bind(format!("deleted-{short}"))
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE barber_details SET visibility = 'DRAFT' WHERE profile_id = (SELECT id FROM profiles WHERE user_id = $1)").bind(uid).execute(&mut *tx).await?;
    sqlx::query("UPDATE barber_shop_associations SET left_at = now(), ended_reason = 'SYSTEM_CLEANUP' WHERE left_at IS NULL AND barber_id = (SELECT id FROM profiles WHERE user_id = $1)").bind(uid).execute(&mut *tx).await?;
    sqlx::query("UPDATE appointments SET status = 'CANCELED' WHERE status = 'BOOKED' AND starts_at > now() AND (customer_user_id = $1 OR barber_id = (SELECT id FROM profiles WHERE user_id = $1))").bind(uid).execute(&mut *tx).await?;
    sqlx::query("UPDATE shop_memberships SET status = 'REVOKED', revoked_at = now() WHERE user_id = $1 AND status = 'ACTIVE'").bind(uid).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(uid).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, "sid=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0".to_string())]))
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicBarber {
    id: Uuid,
    slug: String,
    display_name: String,
    bio: Option<String>,
    photo_url: Option<String>,
    specialties: Vec<String>,
    experience_years: Option<i32>,
    accepting_new_clients: bool,
}

const PUB_COLS: &str = "p.id, p.slug, p.display_name, p.bio, p.photo_url, b.specialties, b.experience_years, b.accepting_new_clients";

pub async fn list_barbers(State(s): State<AppState>) -> R<Json<Value>> {
    let rows: Vec<PublicBarber> = sqlx::query_as(&format!(
        "SELECT {PUB_COLS} FROM barber_details b JOIN profiles p ON p.id = b.profile_id
         JOIN users u ON u.id = p.user_id WHERE b.visibility = 'LISTED' AND u.is_deleted = false ORDER BY p.display_name LIMIT 100"
    ))
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(rows)))
}

pub async fn public_barber(State(s): State<AppState>, Path(slug): Path<String>) -> R<Json<Value>> {
    let b: PublicBarber = sqlx::query_as(&format!(
        "SELECT {PUB_COLS} FROM barber_details b JOIN profiles p ON p.id = b.profile_id
         JOIN users u ON u.id = p.user_id WHERE p.slug = $1 AND b.visibility = 'LISTED' AND u.is_deleted = false"
    ))
    .bind(&slug)
    .fetch_optional(&s.db)
    .await?
    .ok_or(AppError::NotFound("Barber not found"))?;
    let shops: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT s.id, s.name, s.slug FROM barber_shop_associations a JOIN shops s ON s.id = a.shop_id
         WHERE a.barber_id = $1 AND a.left_at IS NULL AND s.status = 'ACTIVE' AND s.is_deleted = false",
    )
    .bind(b.id)
    .fetch_all(&s.db)
    .await?;
    let shops: Vec<Value> = shops.into_iter().map(|(id, name, slug)| json!({ "id": id, "name": name, "slug": slug })).collect();
    Ok(Json(json!({ "barber": b, "shops": shops })))
}
