use crate::{auth::*, error::*, AppState};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::NaiveTime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    id: Uuid,
    name: String,
    slug: String,
    description: Option<String>,
    phone_number: Option<String>,
    email: Option<String>,
    website: Option<String>,
    address_line_1: Option<String>,
    address_line_2: Option<String>,
    city: Option<String>,
    state_region: Option<String>,
    postal_code: Option<String>,
    country_code: Option<String>,
    formatted_address: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    timezone: String,
    status: String,
}

const SHOP_COLS: &str = "id, name, slug, description, phone_number, email, website, address_line_1, address_line_2, city, state_region, postal_code, country_code, formatted_address, latitude, longitude, timezone, status";

pub async fn require_role(db: &PgPool, shop_id: Uuid, uid: Uuid, roles: &[&str]) -> R<String> {
    let role: Option<String> = sqlx::query_scalar(
        "SELECT m.role FROM shop_memberships m JOIN shops s ON s.id = m.shop_id
         WHERE m.shop_id = $1 AND m.user_id = $2 AND m.status = 'ACTIVE' AND s.is_deleted = false",
    )
    .bind(shop_id)
    .bind(uid)
    .fetch_optional(db)
    .await?;
    match role {
        Some(r) if roles.contains(&r.as_str()) => Ok(r),
        _ => Err(AppError::Forbidden),
    }
}

const ALL: &[&str] = &["OWNER", "MANAGER", "STAFF"];
const MGR: &[&str] = &["OWNER", "MANAGER"];

async fn load_shop(db: &PgPool, id: Uuid) -> R<Shop> {
    sqlx::query_as(&format!("SELECT {SHOP_COLS} FROM shops WHERE id = $1 AND is_deleted = false"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("Shop not found"))
}

async fn valid_tz(db: &PgPool, tz: &str) -> R<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_timezone_names WHERE name = $1)").bind(tz).fetch_one(db).await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateShop {
    name: String,
    timezone: String,
}

pub async fn create_shop(State(s): State<AppState>, AuthUser(uid): AuthUser, Json(b): Json<CreateShop>) -> R<(StatusCode, Json<Shop>)> {
    let name = b.name.trim().to_string();
    if name.is_empty() || name.len() > 255 {
        return bad("Shop name must be 1-255 characters");
    }
    if !valid_tz(&s.db, &b.timezone).await? {
        return bad("Unknown timezone (use an IANA name such as Asia/Dushanbe)");
    }
    let mut tx = s.db.begin().await?;
    let slug = unique_slug(&mut tx, "shops", &name).await?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO shops (name, slug, timezone) VALUES ($1, $2, $3) RETURNING id")
        .bind(&name)
        .bind(slug)
        .bind(&b.timezone)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO shop_memberships (shop_id, user_id, role) VALUES ($1, $2, 'OWNER')").bind(id).bind(uid).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(load_shop(&s.db, id).await?)))
}

pub async fn list_shops(State(s): State<AppState>, Query(q): Query<HashMap<String, String>>) -> R<Json<Vec<Shop>>> {
    let city = q.get("city").cloned();
    let rows = sqlx::query_as(&format!(
        "SELECT {SHOP_COLS} FROM shops WHERE status = 'ACTIVE' AND is_deleted = false
         AND ($1::text IS NULL OR LOWER(city) = LOWER($1)) ORDER BY name LIMIT 100"
    ))
    .bind(city)
    .fetch_all(&s.db)
    .await?;
    Ok(Json(rows))
}

pub async fn my_shops(State(s): State<AppState>, AuthUser(uid): AuthUser) -> R<Json<Value>> {
    let rows: Vec<(Uuid, String, String, String, String)> = sqlx::query_as(
        "SELECT s.id, s.name, s.slug, s.status, m.role FROM shop_memberships m JOIN shops s ON s.id = m.shop_id
         WHERE m.user_id = $1 AND m.status = 'ACTIVE' AND s.is_deleted = false ORDER BY s.name",
    )
    .bind(uid)
    .fetch_all(&s.db)
    .await?;
    let out: Vec<Value> = rows.into_iter().map(|(id, name, slug, status, role)| json!({"id": id, "name": name, "slug": slug, "status": status, "role": role})).collect();
    Ok(Json(json!(out)))
}

pub async fn get_shop(State(s): State<AppState>, Path(id): Path<Uuid>) -> R<Json<Shop>> {
    Ok(Json(load_shop(&s.db, id).await?))
}

pub async fn get_shop_by_slug(State(s): State<AppState>, Path(slug): Path<String>) -> R<Json<Shop>> {
    let shop = sqlx::query_as(&format!("SELECT {SHOP_COLS} FROM shops WHERE slug = $1 AND is_deleted = false"))
        .bind(slug)
        .fetch_optional(&s.db)
        .await?
        .ok_or(AppError::NotFound("Shop not found"))?;
    Ok(Json(shop))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateShop {
    name: Option<String>,
    description: Option<String>,
    phone_number: Option<String>,
    email: Option<String>,
    website: Option<String>,
    address_line_1: Option<String>,
    address_line_2: Option<String>,
    city: Option<String>,
    state_region: Option<String>,
    postal_code: Option<String>,
    country_code: Option<String>,
    formatted_address: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

pub async fn update_shop(State(s): State<AppState>, AuthUser(uid): AuthUser, Path(id): Path<Uuid>, Json(b): Json<UpdateShop>) -> R<Json<Shop>> {
    require_role(&s.db, id, uid, MGR).await?;
    if b.name.as_ref().map_or(false, |n| n.trim().is_empty() || n.len() > 255) {
        return bad("Shop name must be 1-255 characters");
    }
    if b.country_code.as_ref().map_or(false, |c| c.len() != 2) {
        return bad("Country code must be 2 letters");
    }
    if b.latitude.map_or(false, |v| !(-90.0..=90.0).contains(&v)) || b.longitude.map_or(false, |v| !(-180.0..=180.0).contains(&v)) {
        return bad("Invalid coordinates");
    }
    sqlx::query(
        "UPDATE shops SET name = COALESCE($2, name), description = COALESCE($3, description),
         phone_number = COALESCE($4, phone_number), email = COALESCE($5, email), website = COALESCE($6, website),
         address_line_1 = COALESCE($7, address_line_1), address_line_2 = COALESCE($8, address_line_2),
         city = COALESCE($9, city), state_region = COALESCE($10, state_region), postal_code = COALESCE($11, postal_code),
         country_code = COALESCE(UPPER($12), country_code), formatted_address = COALESCE($13, formatted_address),
         latitude = COALESCE($14, latitude), longitude = COALESCE($15, longitude), updated_at = now()
         WHERE id = $1 AND is_deleted = false",
    )
    .bind(id)
    .bind(b.name.map(|n| n.trim().to_string()))
    .bind(b.description)
    .bind(b.phone_number)
    .bind(b.email)
    .bind(b.website)
    .bind(b.address_line_1)
    .bind(b.address_line_2)
    .bind(b.city)
    .bind(b.state_region)
    .bind(b.postal_code)
    .bind(b.country_code)
    .bind(b.formatted_address)
    .bind(b.latitude)
    .bind(b.longitude)
    .execute(&s.db)
    .await?;
    Ok(Json(load_shop(&s.db, id).await?))
}

async fn set_status(db: &PgPool, id: Uuid, uid: Uuid, from: &[&str], to: &str, roles: &[&str]) -> R<Shop> {
    require_role(db, id, uid, roles).await?;
    let cur: String = sqlx::query_scalar("SELECT status FROM shops WHERE id = $1 AND is_deleted = false").bind(id).fetch_optional(db).await?.ok_or(AppError::NotFound("Shop not found"))?;
    if !from.contains(&cur.as_str()) {
        return Err(AppError::Conflict(format!("Cannot change a {cur} shop to {to}")));
    }
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE shops SET status = $2, updated_at = now() WHERE id = $1").bind(id).bind(to).execute(&mut *tx).await?;
    if to == "CLOSED" {
        sqlx::query("UPDATE barber_shop_associations SET left_at = now(), ended_reason = 'SHOP_CLOSED' WHERE shop_id = $1 AND left_at IS NULL").bind(id).execute(&mut *tx).await?;
        sqlx::query("UPDATE appointments SET status = 'CANCELED' WHERE shop_id = $1 AND status = 'BOOKED' AND starts_at > now()").bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    load_shop(db, id).await
}

pub async fn activate(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Shop>> {
    Ok(Json(set_status(&s.db, id, u, &["DRAFT", "SUSPENDED"], "ACTIVE", MGR).await?))
}
pub async fn suspend(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Shop>> {
    Ok(Json(set_status(&s.db, id, u, &["ACTIVE"], "SUSPENDED", MGR).await?))
}
pub async fn close(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Shop>> {
    Ok(Json(set_status(&s.db, id, u, &["DRAFT", "ACTIVE", "SUSPENDED"], "CLOSED", &["OWNER"]).await?))
}

pub async fn delete_shop(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<StatusCode> {
    require_role(&s.db, id, u, &["OWNER"]).await?;
    let mut tx = s.db.begin().await?;
    sqlx::query("UPDATE shops SET is_deleted = true, deleted_at = now(), status = 'CLOSED' WHERE id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE shop_memberships SET status = 'REVOKED', revoked_at = now() WHERE shop_id = $1 AND status = 'ACTIVE'").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE barber_shop_associations SET left_at = now(), ended_reason = 'SHOP_CLOSED' WHERE shop_id = $1 AND left_at IS NULL").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE appointments SET status = 'CANCELED' WHERE shop_id = $1 AND status = 'BOOKED' AND starts_at > now()").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- memberships ----------

pub async fn list_memberships(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Value>> {
    require_role(&s.db, id, u, ALL).await?;
    let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT us.id, us.name, us.email, m.role FROM shop_memberships m JOIN users us ON us.id = m.user_id
         WHERE m.shop_id = $1 AND m.status = 'ACTIVE' ORDER BY m.created_at",
    )
    .bind(id)
    .fetch_all(&s.db)
    .await?;
    let out: Vec<Value> = rows.into_iter().map(|(uid, name, email, role)| json!({"userId": uid, "name": name, "email": email, "role": role})).collect();
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddMembership {
    user_id: Option<Uuid>,
    email: Option<String>,
    role: String,
}

pub async fn add_membership(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<AddMembership>) -> R<StatusCode> {
    let caller = require_role(&s.db, id, u, MGR).await?;
    match b.role.as_str() {
        "STAFF" => {}
        "MANAGER" if caller == "OWNER" => {}
        _ => return Err(AppError::Forbidden),
    }
    let target = match (b.user_id, &b.email) {
        (Some(x), _) => x,
        (None, Some(e)) => user_id_by_email(&s.db, e).await?.ok_or(AppError::NotFound("No user with that email has signed in yet"))?,
        _ => return bad("Provide userId or email"),
    };
    sqlx::query(
        "INSERT INTO shop_memberships (shop_id, user_id, role) VALUES ($1, $2, $3)
         ON CONFLICT (shop_id, user_id) DO UPDATE SET role = EXCLUDED.role, status = 'ACTIVE', revoked_at = NULL
         WHERE shop_memberships.role <> 'OWNER'",
    )
    .bind(id)
    .bind(target)
    .bind(&b.role)
    .execute(&s.db)
    .await?;
    Ok(StatusCode::CREATED)
}

pub async fn remove_membership(State(s): State<AppState>, AuthUser(u): AuthUser, Path((id, target)): Path<(Uuid, Uuid)>) -> R<StatusCode> {
    let caller = require_role(&s.db, id, u, ALL).await?;
    let target_role: String = sqlx::query_scalar("SELECT role FROM shop_memberships WHERE shop_id = $1 AND user_id = $2 AND status = 'ACTIVE'")
        .bind(id).bind(target).fetch_optional(&s.db).await?.ok_or(AppError::NotFound("Membership not found"))?;
    if target_role == "OWNER" {
        return bad("The owner cannot be removed");
    }
    let allowed = u == target || caller == "OWNER" || (caller == "MANAGER" && target_role == "STAFF");
    if !allowed {
        return Err(AppError::Forbidden);
    }
    sqlx::query("UPDATE shop_memberships SET status = 'REVOKED', revoked_at = now() WHERE shop_id = $1 AND user_id = $2").bind(id).bind(target).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- seats ----------

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seat {
    id: Uuid,
    name: String,
    status: String,
}

pub async fn list_seats(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Vec<Seat>>> {
    require_role(&s.db, id, u, ALL).await?;
    Ok(Json(sqlx::query_as("SELECT id, name, status FROM seats WHERE shop_id = $1 AND status <> 'REMOVED' ORDER BY name").bind(id).fetch_all(&s.db).await?))
}

#[derive(Deserialize)]
pub struct AddSeat {
    name: String,
}

pub async fn add_seat(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<AddSeat>) -> R<(StatusCode, Json<Seat>)> {
    require_role(&s.db, id, u, MGR).await?;
    let name = b.name.trim().to_string();
    if name.is_empty() || name.len() > 100 {
        return bad("Seat name must be 1-100 characters");
    }
    let seat = sqlx::query_as("INSERT INTO seats (shop_id, name) VALUES ($1, $2) RETURNING id, name, status").bind(id).bind(name).fetch_one(&s.db).await?;
    Ok((StatusCode::CREATED, Json(seat)))
}

pub async fn remove_seat(State(s): State<AppState>, AuthUser(u): AuthUser, Path((id, seat)): Path<(Uuid, Uuid)>) -> R<StatusCode> {
    require_role(&s.db, id, u, MGR).await?;
    // Soft remove and rename so the name can be reused (UNIQUE shop_id+name).
    sqlx::query("UPDATE seats SET status = 'REMOVED', removed_at = now(), name = name || ' (removed ' || substr(id::text, 1, 6) || ')' WHERE id = $1 AND shop_id = $2")
        .bind(seat).bind(id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- barbers, invitations ----------

pub async fn barber_profile_id(db: &PgPool, uid: Uuid) -> R<Uuid> {
    sqlx::query_scalar("SELECT b.profile_id FROM barber_details b JOIN profiles p ON p.id = b.profile_id WHERE p.user_id = $1")
        .bind(uid)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::BadRequest("Enroll as a barber first".into()))
}

pub async fn list_barbers(State(s): State<AppState>, Path(id): Path<Uuid>) -> R<Json<Value>> {
    load_shop(&s.db, id).await?;
    let rows: Vec<(Uuid, String, String, Vec<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT p.id, p.display_name, p.slug, b.specialties, se.name, p.claimed
         FROM barber_shop_associations a JOIN barber_details b ON b.profile_id = a.barber_id
         JOIN profiles p ON p.id = b.profile_id LEFT JOIN seats se ON se.id = a.default_seat_id
         WHERE a.shop_id = $1 AND a.left_at IS NULL ORDER BY p.display_name",
    )
    .bind(id)
    .fetch_all(&s.db)
    .await?;
    let out: Vec<Value> = rows.into_iter().map(|(id, n, sl, sp, seat, claimed)| json!({"id": id, "displayName": n, "slug": sl, "specialties": sp, "seat": seat, "claimed": claimed})).collect();
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhostReq {
    email: String,
    name: String,
    seat_id: Option<Uuid>,
}

pub async fn add_ghost(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<GhostReq>) -> R<StatusCode> {
    require_role(&s.db, id, u, MGR).await?;
    let email = b.email.trim().to_lowercase();
    let name = b.name.trim().to_string();
    if !email.contains('@') || name.is_empty() {
        return bad("Name and a valid email are required");
    }
    if user_id_by_email(&s.db, &email).await?.is_some() {
        return Err(AppError::Conflict("A user with this email already exists. Invite them instead.".into()));
    }
    let mut tx = s.db.begin().await?;
    let gid = create_user_with_profile(&mut tx, &email, &name, false, Some(u)).await?;
    let pid: Uuid = sqlx::query_scalar("SELECT id FROM profiles WHERE user_id = $1").bind(gid).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO barber_details (profile_id, visibility) VALUES ($1, 'LISTED')").bind(pid).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO barber_shop_associations (barber_id, shop_id, default_seat_id) VALUES ($1, $2, $3)").bind(pid).bind(id).bind(b.seat_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteReq {
    barber_id: Uuid,
}

pub async fn invite_barber(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<InviteReq>) -> R<StatusCode> {
    require_role(&s.db, id, u, MGR).await?;
    let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM barber_shop_associations WHERE barber_id = $1 AND shop_id = $2 AND left_at IS NULL)").bind(b.barber_id).bind(id).fetch_one(&s.db).await?;
    if active {
        return Err(AppError::Conflict("Barber is already in this shop".into()));
    }
    let pending: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM shop_barber_invitations WHERE barber_id = $1 AND shop_id = $2 AND status = 'PENDING')").bind(b.barber_id).bind(id).fetch_one(&s.db).await?;
    if pending {
        return Err(AppError::Conflict("An invitation is already pending".into()));
    }
    sqlx::query("INSERT INTO shop_barber_invitations (shop_id, barber_id, invited_by_user_id) VALUES ($1, $2, $3)").bind(id).bind(b.barber_id).bind(u).execute(&s.db).await?;
    Ok(StatusCode::CREATED)
}

pub async fn my_invitations(State(s): State<AppState>, AuthUser(u): AuthUser) -> R<Json<Value>> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT i.id, s.id, s.name FROM shop_barber_invitations i JOIN shops s ON s.id = i.shop_id
         JOIN profiles p ON p.id = i.barber_id WHERE p.user_id = $1 AND i.status = 'PENDING' AND s.is_deleted = false ORDER BY i.created_at DESC",
    )
    .bind(u)
    .fetch_all(&s.db)
    .await?;
    let out: Vec<Value> = rows.into_iter().map(|(id, sid, name)| json!({"id": id, "shopId": sid, "shopName": name})).collect();
    Ok(Json(json!(out)))
}

async fn respond(db: &PgPool, uid: Uuid, inv: Uuid, accept: bool) -> R<StatusCode> {
    let pid = barber_profile_id(db, uid).await?;
    let mut tx = db.begin().await?;
    let row: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE shop_barber_invitations SET status = $3, responded_at = now()
         WHERE id = $1 AND barber_id = $2 AND status = 'PENDING' RETURNING shop_id",
    )
    .bind(inv)
    .bind(pid)
    .bind(if accept { "ACCEPTED" } else { "DECLINED" })
    .fetch_optional(&mut *tx)
    .await?;
    let shop_id = row.ok_or(AppError::NotFound("Invitation not found or already answered"))?.0;
    if accept {
        sqlx::query("INSERT INTO barber_shop_associations (barber_id, shop_id) VALUES ($1, $2)").bind(pid).bind(shop_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::OK)
}

pub async fn accept_invitation(State(s): State<AppState>, AuthUser(u): AuthUser, Path(inv): Path<Uuid>) -> R<StatusCode> {
    respond(&s.db, u, inv, true).await
}
pub async fn decline_invitation(State(s): State<AppState>, AuthUser(u): AuthUser, Path(inv): Path<Uuid>) -> R<StatusCode> {
    respond(&s.db, u, inv, false).await
}

async fn end_assoc(db: &PgPool, shop: Uuid, barber: Uuid, reason: &str) -> R<()> {
    let n = sqlx::query("UPDATE barber_shop_associations SET left_at = now(), ended_reason = $3 WHERE shop_id = $1 AND barber_id = $2 AND left_at IS NULL")
        .bind(shop).bind(barber).bind(reason).execute(db).await?.rows_affected();
    if n == 0 {
        return Err(AppError::NotFound("Barber is not part of this shop"));
    }
    sqlx::query("UPDATE appointments SET status = 'CANCELED' WHERE shop_id = $1 AND barber_id = $2 AND status = 'BOOKED' AND starts_at > now()").bind(shop).bind(barber).execute(db).await?;
    Ok(())
}

pub async fn leave_shop(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<StatusCode> {
    let pid = barber_profile_id(&s.db, u).await?;
    end_assoc(&s.db, id, pid, "BARBER_LEFT").await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_barber(State(s): State<AppState>, AuthUser(u): AuthUser, Path((id, barber)): Path<(Uuid, Uuid)>) -> R<StatusCode> {
    require_role(&s.db, id, u, MGR).await?;
    end_assoc(&s.db, id, barber, "SHOP_REMOVED").await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- operating hours ----------

fn parse_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S")).ok()
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoursDto {
    day_of_week: i16,
    opens_at: String,
    closes_at: String,
}

async fn read_hours(db: &PgPool, id: Uuid) -> R<Vec<HoursDto>> {
    let rows: Vec<(i16, NaiveTime, NaiveTime)> = sqlx::query_as("SELECT day_of_week, opens_at, closes_at FROM shop_operating_hours WHERE shop_id = $1 ORDER BY day_of_week, opens_at").bind(id).fetch_all(db).await?;
    Ok(rows.into_iter().map(|(d, o, c)| HoursDto { day_of_week: d, opens_at: o.format("%H:%M").to_string(), closes_at: c.format("%H:%M").to_string() }).collect())
}

pub async fn get_hours(State(s): State<AppState>, Path(id): Path<Uuid>) -> R<Json<Vec<HoursDto>>> {
    load_shop(&s.db, id).await?;
    Ok(Json(read_hours(&s.db, id).await?))
}

pub async fn set_hours(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<Vec<HoursDto>>) -> R<Json<Vec<HoursDto>>> {
    require_role(&s.db, id, u, MGR).await?;
    let mut parsed = vec![];
    for h in &b {
        let (o, c) = match (parse_time(&h.opens_at), parse_time(&h.closes_at)) {
            (Some(o), Some(c)) => (o, c),
            _ => return bad("Times must look like 09:00"),
        };
        if !(1..=7).contains(&h.day_of_week) || o >= c {
            return bad("Day must be 1 (Mon) to 7 (Sun) and opening must be before closing");
        }
        parsed.push((h.day_of_week, o, c));
    }
    let mut tx = s.db.begin().await?;
    sqlx::query("DELETE FROM shop_operating_hours WHERE shop_id = $1").bind(id).execute(&mut *tx).await?;
    for (d, o, c) in parsed {
        sqlx::query("INSERT INTO shop_operating_hours (shop_id, day_of_week, opens_at, closes_at) VALUES ($1, $2, $3, $4)").bind(id).bind(d).bind(o).bind(c).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(read_hours(&s.db, id).await?))
}
