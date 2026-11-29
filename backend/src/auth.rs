use crate::{error::*, AppState};
use axum::{
    async_trait,
    extract::{FromRequestParts, State},
    http::{header, request::Parts, HeaderMap},
    response::IntoResponse,
    Json,
};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

pub struct AuthUser(pub Uuid);

pub fn sha(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

fn cookie_value(h: &HeaderMap, name: &str) -> Option<String> {
    let raw = h.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let sid = cookie_value(&parts.headers, "sid").ok_or(AppError::Unauthorized)?;
        let row: Option<(Uuid,)> = sqlx::query_as(
            "SELECT s.user_id FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.id_hash = $1 AND s.expires_at > now() AND u.is_deleted = false",
        )
        .bind(sha(&sid))
        .fetch_optional(&state.db)
        .await?;
        row.map(|r| AuthUser(r.0)).ok_or(AppError::Unauthorized)
    }
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    let t: String = t.chars().take(40).collect();
    if t.is_empty() { "item".into() } else { t }
}

/// `table` must be a trusted constant ("profiles" or "shops").
pub async fn unique_slug(tx: &mut Transaction<'_, Postgres>, table: &str, base: &str) -> R<String> {
    let base = slugify(base);
    let mut candidate = base.clone();
    for _ in 0..8 {
        let taken: bool = sqlx::query_scalar(&format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE slug = $1)"))
            .bind(&candidate)
            .fetch_one(&mut **tx)
            .await?;
        if !taken {
            return Ok(candidate);
        }
        candidate = format!("{}-{}", base, &random_token()[..4]);
    }
    Ok(format!("{}-{}", base, &random_token()[..10]))
}

pub async fn create_user_with_profile(
    tx: &mut Transaction<'_, Postgres>,
    email: &str,
    name: &str,
    claimed: bool,
    created_by: Option<Uuid>,
) -> R<Uuid> {
    let uid: Uuid = sqlx::query_scalar("INSERT INTO users (email, name, is_claimed) VALUES ($1, $2, $3) RETURNING id")
        .bind(email)
        .bind(name)
        .bind(claimed)
        .fetch_one(&mut **tx)
        .await?;
    let slug = unique_slug(tx, "profiles", name).await?;
    sqlx::query("INSERT INTO profiles (user_id, display_name, slug, claimed, created_by_user_id) VALUES ($1, $2, $3, $4, $5)")
        .bind(uid)
        .bind(name)
        .bind(slug)
        .bind(claimed)
        .bind(created_by)
        .execute(&mut **tx)
        .await?;
    Ok(uid)
}

#[derive(Deserialize)]
pub struct EmailReq {
    email: String,
}

pub async fn request_link(State(s): State<AppState>, Json(b): Json<EmailReq>) -> R<Json<Value>> {
    let email = b.email.trim().to_lowercase();
    if !email.contains('@') || email.len() > 255 || email.len() < 3 {
        return bad("Please enter a valid email address");
    }
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM magic_link_tokens WHERE email = $1 AND created_at > now() - interval '15 minutes'",
    )
    .bind(&email)
    .fetch_one(&s.db)
    .await?;
    if recent >= 3 {
        return Err(AppError::TooMany);
    }
    let token = random_token();
    sqlx::query("INSERT INTO magic_link_tokens (token_hash, email, expires_at) VALUES ($1, $2, now() + interval '15 minutes')")
        .bind(sha(&token))
        .bind(&email)
        .execute(&s.db)
        .await?;
    let link = format!("{}/auth/verify?token={}", s.cfg.frontend_url, token);
    // No SMTP in this build: the link is logged. In development it is also returned to the browser.
    tracing::info!("MAGIC LINK for {email}: {link}");
    let mut out = json!({ "message": "If that email is valid, a magic link has been sent." });
    if s.cfg.dev_return_link {
        out["devLink"] = json!(link);
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct VerifyReq {
    token: String,
}

pub async fn verify(State(s): State<AppState>, Json(b): Json<VerifyReq>) -> R<impl IntoResponse> {
    let mut tx = s.db.begin().await?;
    let row: Option<(String,)> = sqlx::query_as(
        "UPDATE magic_link_tokens SET used_at = now()
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING email",
    )
    .bind(sha(&b.token))
    .fetch_optional(&mut *tx)
    .await?;
    let email = match row {
        Some(r) => r.0,
        None => return bad("This link is invalid or has expired"),
    };
    let existing: Option<(Uuid, bool)> =
        sqlx::query_as("SELECT id, is_claimed FROM users WHERE LOWER(email) = $1 AND is_deleted = false")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    let uid = match existing {
        Some((id, claimed)) => {
            if !claimed {
                sqlx::query("UPDATE users SET is_claimed = true, updated_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
                sqlx::query("UPDATE profiles SET claimed = true, updated_at = now() WHERE user_id = $1").bind(id).execute(&mut *tx).await?;
            }
            id
        }
        None => {
            let name = email.split('@').next().unwrap_or("user").to_string();
            create_user_with_profile(&mut tx, &email, &name, true, None).await?
        }
    };
    let sid = random_token();
    sqlx::query("INSERT INTO sessions (id_hash, user_id, expires_at) VALUES ($1, $2, now() + interval '30 days')")
        .bind(sha(&sid))
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let secure = if s.cfg.cookie_secure { "; Secure" } else { "" };
    let cookie = format!("sid={sid}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000{secure}");
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "redirectUrl": "/dashboard" }))))
}

pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> R<impl IntoResponse> {
    if let Some(sid) = cookie_value(&headers, "sid") {
        sqlx::query("DELETE FROM sessions WHERE id_hash = $1").bind(sha(&sid)).execute(&s.db).await?;
    }
    Ok(([(header::SET_COOKIE, "sid=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0".to_string())], Json(json!({ "ok": true }))))
}

pub async fn me(State(s): State<AppState>, AuthUser(uid): AuthUser) -> R<Json<Value>> {
    let (id, email, name): (Uuid, String, String) = sqlx::query_as("SELECT id, email, name FROM users WHERE id = $1")
        .bind(uid)
        .fetch_one(&s.db)
        .await?;
    Ok(Json(json!({ "id": id, "email": email, "name": name })))
}

pub async fn user_id_by_email(db: &PgPool, email: &str) -> R<Option<Uuid>> {
    Ok(sqlx::query_scalar("SELECT id FROM users WHERE LOWER(email) = $1 AND is_deleted = false")
        .bind(email.trim().to_lowercase())
        .fetch_optional(db)
        .await?)
}
