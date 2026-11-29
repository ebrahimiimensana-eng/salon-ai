use crate::{auth::AuthUser, error::*, shops::{barber_profile_id, require_role}, AppState};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

// ---------- service catalog ----------

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    id: Uuid,
    name: String,
    duration_minutes: i32,
    price_cents: i32,
}

pub async fn list_services(State(s): State<AppState>, Path(id): Path<Uuid>) -> R<Json<Vec<Service>>> {
    Ok(Json(
        sqlx::query_as("SELECT id, name, duration_minutes, price_cents FROM services WHERE shop_id = $1 AND active = true ORDER BY name")
            .bind(id)
            .fetch_all(&s.db)
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewService {
    name: String,
    duration_minutes: i32,
    price_cents: i32,
}

pub async fn add_service(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>, Json(b): Json<NewService>) -> R<(StatusCode, Json<Service>)> {
    require_role(&s.db, id, u, &["OWNER", "MANAGER"]).await?;
    let name = b.name.trim().to_string();
    if name.is_empty() || name.len() > 150 || !(5..=480).contains(&b.duration_minutes) || b.price_cents < 0 {
        return bad("Name required, duration 5-480 minutes, price must not be negative");
    }
    let row = sqlx::query_as("INSERT INTO services (shop_id, name, duration_minutes, price_cents) VALUES ($1, $2, $3, $4) RETURNING id, name, duration_minutes, price_cents")
        .bind(id).bind(name).bind(b.duration_minutes).bind(b.price_cents).fetch_one(&s.db).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn remove_service(State(s): State<AppState>, AuthUser(u): AuthUser, Path((id, sid)): Path<(Uuid, Uuid)>) -> R<StatusCode> {
    require_role(&s.db, id, u, &["OWNER", "MANAGER"]).await?;
    sqlx::query("UPDATE services SET active = false WHERE id = $1 AND shop_id = $2").bind(sid).bind(id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- availability (slots computed at query time) ----------

const STEP_MINUTES: i64 = 30;

async fn slots(db: &PgPool, shop: Uuid, barber: Uuid, duration: i32, date: NaiveDate) -> R<Vec<DateTime<Utc>>> {
    // Opening windows for that local date, converted to UTC using the shop's timezone.
    let windows: Vec<(DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT (($2::date + h.opens_at) AT TIME ZONE s.timezone), (($2::date + h.closes_at) AT TIME ZONE s.timezone)
         FROM shop_operating_hours h JOIN shops s ON s.id = h.shop_id
         WHERE h.shop_id = $1 AND h.day_of_week = EXTRACT(ISODOW FROM $2::date)::int2 ORDER BY h.opens_at",
    )
    .bind(shop)
    .bind(date)
    .fetch_all(db)
    .await?;
    if windows.is_empty() {
        return Ok(vec![]);
    }
    let lo = windows.iter().map(|w| w.0).min().unwrap();
    let hi = windows.iter().map(|w| w.1).max().unwrap();
    let busy: Vec<(DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT starts_at, ends_at FROM appointments WHERE barber_id = $1 AND status = 'BOOKED' AND starts_at < $3 AND ends_at > $2",
    )
    .bind(barber)
    .bind(lo)
    .bind(hi)
    .fetch_all(db)
    .await?;
    let now = Utc::now();
    let dur = Duration::minutes(duration as i64);
    let mut out = vec![];
    for (ws, we) in windows {
        let mut t = ws;
        while t + dur <= we {
            if t > now && !busy.iter().any(|(bs, be)| t < *be && t + dur > *bs) {
                out.push(t);
            }
            t += Duration::minutes(STEP_MINUTES);
        }
    }
    Ok(out)
}

async fn check_bookable(db: &PgPool, shop: Uuid, barber: Uuid) -> R<()> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM barber_shop_associations a JOIN shops s ON s.id = a.shop_id
         WHERE a.shop_id = $1 AND a.barber_id = $2 AND a.left_at IS NULL AND s.status = 'ACTIVE' AND s.is_deleted = false)",
    )
    .bind(shop)
    .bind(barber)
    .fetch_one(db)
    .await?;
    if ok { Ok(()) } else { bad("This barber is not bookable at this shop") }
}

pub async fn availability(State(s): State<AppState>, Path(shop): Path<Uuid>, Query(q): Query<HashMap<String, String>>) -> R<Json<Value>> {
    let barber: Uuid = q.get("barberId").and_then(|v| v.parse().ok()).ok_or(AppError::BadRequest("barberId is required".into()))?;
    let service: Uuid = q.get("serviceId").and_then(|v| v.parse().ok()).ok_or(AppError::BadRequest("serviceId is required".into()))?;
    let date: NaiveDate = q.get("date").and_then(|v| v.parse().ok()).ok_or(AppError::BadRequest("date must look like 2026-12-01".into()))?;
    check_bookable(&s.db, shop, barber).await?;
    let dur: i32 = sqlx::query_scalar("SELECT duration_minutes FROM services WHERE id = $1 AND shop_id = $2 AND active = true")
        .bind(service).bind(shop).fetch_optional(&s.db).await?.ok_or(AppError::NotFound("Service not found"))?;
    let list = slots(&s.db, shop, barber, dur, date).await?;
    Ok(Json(json!({ "slots": list })))
}

// ---------- appointments ----------

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Appointment {
    id: Uuid,
    shop_id: Uuid,
    shop_name: String,
    barber_id: Uuid,
    barber_name: String,
    service_name: String,
    price_cents: i32,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    status: String,
    customer_name: String,
}

const APPT_SELECT: &str = "SELECT a.id, a.shop_id, s.name AS shop_name, a.barber_id, bp.display_name AS barber_name,
  sv.name AS service_name, sv.price_cents, a.starts_at, a.ends_at, a.status, cu.name AS customer_name
  FROM appointments a JOIN shops s ON s.id = a.shop_id JOIN profiles bp ON bp.id = a.barber_id
  JOIN services sv ON sv.id = a.service_id JOIN users cu ON cu.id = a.customer_user_id";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookReq {
    shop_id: Uuid,
    barber_id: Uuid,
    service_id: Uuid,
    starts_at: DateTime<Utc>,
}

pub async fn book(State(s): State<AppState>, AuthUser(u): AuthUser, Json(b): Json<BookReq>) -> R<(StatusCode, Json<Appointment>)> {
    check_bookable(&s.db, b.shop_id, b.barber_id).await?;
    let dur: i32 = sqlx::query_scalar("SELECT duration_minutes FROM services WHERE id = $1 AND shop_id = $2 AND active = true")
        .bind(b.service_id).bind(b.shop_id).fetch_optional(&s.db).await?.ok_or(AppError::NotFound("Service not found"))?;
    let mine: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM profiles WHERE id = $1 AND user_id = $2)").bind(b.barber_id).bind(u).fetch_one(&s.db).await?;
    if mine {
        return bad("You cannot book yourself");
    }
    // The slot must be one the server itself would offer for that local date.
    let local_date: NaiveDate = sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE timezone)::date FROM shops WHERE id = $2")
        .bind(b.starts_at).bind(b.shop_id).fetch_one(&s.db).await?;
    let offered = slots(&s.db, b.shop_id, b.barber_id, dur, local_date).await?;
    if !offered.contains(&b.starts_at) {
        return Err(AppError::Conflict("That time is not available".into()));
    }
    let ends = b.starts_at + Duration::minutes(dur as i64);
    // The EXCLUDE constraint in PostgreSQL is the final guard against double-booking races.
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO appointments (shop_id, barber_id, customer_user_id, service_id, starts_at, ends_at) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(b.shop_id).bind(b.barber_id).bind(u).bind(b.service_id).bind(b.starts_at).bind(ends)
    .fetch_one(&s.db)
    .await?;
    let row = sqlx::query_as(&format!("{APPT_SELECT} WHERE a.id = $1")).bind(id).fetch_one(&s.db).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn my_appointments(State(s): State<AppState>, AuthUser(u): AuthUser) -> R<Json<Vec<Appointment>>> {
    Ok(Json(sqlx::query_as(&format!("{APPT_SELECT} WHERE a.customer_user_id = $1 ORDER BY a.starts_at DESC LIMIT 200")).bind(u).fetch_all(&s.db).await?))
}

pub async fn barber_agenda(State(s): State<AppState>, AuthUser(u): AuthUser) -> R<Json<Vec<Appointment>>> {
    let pid = barber_profile_id(&s.db, u).await?;
    Ok(Json(sqlx::query_as(&format!("{APPT_SELECT} WHERE a.barber_id = $1 AND a.ends_at > now() - interval '1 day' ORDER BY a.starts_at LIMIT 200")).bind(pid).fetch_all(&s.db).await?))
}

pub async fn shop_appointments(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Vec<Appointment>>> {
    require_role(&s.db, id, u, &["OWNER", "MANAGER", "STAFF"]).await?;
    Ok(Json(sqlx::query_as(&format!("{APPT_SELECT} WHERE a.shop_id = $1 AND a.ends_at > now() - interval '1 day' ORDER BY a.starts_at LIMIT 300")).bind(id).fetch_all(&s.db).await?))
}

pub async fn cancel(State(s): State<AppState>, AuthUser(u): AuthUser, Path(id): Path<Uuid>) -> R<Json<Value>> {
    let row: (Uuid, Uuid, Uuid, String) = sqlx::query_as("SELECT customer_user_id, shop_id, barber_id, status FROM appointments WHERE id = $1")
        .bind(id).fetch_optional(&s.db).await?.ok_or(AppError::NotFound("Appointment not found"))?;
    let (customer, shop, barber, status) = row;
    if status != "BOOKED" {
        return Err(AppError::Conflict("Only booked appointments can be canceled".into()));
    }
    let barber_user: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM profiles WHERE id = $1").bind(barber).fetch_optional(&s.db).await?;
    let is_staff = require_role(&s.db, shop, u, &["OWNER", "MANAGER", "STAFF"]).await.is_ok();
    if !(customer == u || barber_user == Some(u) || is_staff) {
        return Err(AppError::Forbidden);
    }
    sqlx::query("UPDATE appointments SET status = 'CANCELED' WHERE id = $1").bind(id).execute(&s.db).await?;
    Ok(Json(json!({ "ok": true })))
}
