use serde::Serialize;
use sqlx::SqlitePool;
use sqlx::types::Json;

use crate::db::new_id;

pub struct Client {
    pub name: String,
    pub redirect_uris: Json<Vec<String>>,
}

pub async fn register_client(
    pool: &SqlitePool,
    name: &str,
    redirect_uris: &[String],
) -> sqlx::Result<String> {
    let (id, redirect_uris) = (new_id(), Json(redirect_uris));
    sqlx::query!(
        "INSERT INTO agent_clients (id, name, redirect_uris, created_at) VALUES (?, ?, ?, unixepoch())",
        id,
        name,
        redirect_uris
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn client(pool: &SqlitePool, id: &str) -> sqlx::Result<Option<Client>> {
    sqlx::query_as!(
        Client,
        r#"SELECT name, redirect_uris AS "redirect_uris: Json<Vec<String>>" FROM agent_clients WHERE id = ?"#,
        id
    )
    .fetch_optional(pool)
    .await
}

pub struct NewGrant<'a> {
    pub user_id: &'a str,
    pub team_id: &'a str,
    pub client_id: &'a str,
    pub client_name: &'a str,
    pub code_hash: &'a str,
    pub code_challenge: &'a str,
    pub redirect_uri: &'a str,
}

pub async fn create_code(pool: &SqlitePool, grant: &NewGrant<'_>, expires_at: i64) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM agent_grants WHERE access_hash IS NULL AND code_expires_at < unixepoch()")
        .execute(pool)
        .await?;
    let id = new_id();
    sqlx::query!(
        "INSERT INTO agent_grants (id, user_id, team_id, client_id, client_name, code_hash,
                                   code_expires_at, code_challenge, redirect_uri, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, unixepoch())",
        id,
        grant.user_id,
        grant.team_id,
        grant.client_id,
        grant.client_name,
        grant.code_hash,
        expires_at,
        grant.code_challenge,
        grant.redirect_uri
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub struct CodeGrant {
    pub id: String,
    pub client_id: String,
    pub code_challenge: String,
    pub redirect_uri: String,
}

pub async fn take_code(pool: &SqlitePool, code_hash: &str) -> sqlx::Result<Option<CodeGrant>> {
    sqlx::query_as!(
        CodeGrant,
        r#"UPDATE agent_grants SET code_hash = NULL
           WHERE code_hash = ? AND code_expires_at > unixepoch()
           RETURNING id AS "id!", client_id AS "client_id!", code_challenge AS "code_challenge!",
                     redirect_uri AS "redirect_uri!""#,
        code_hash
    )
    .fetch_optional(pool)
    .await
}

pub struct Tokens<'a> {
    pub access_hash: &'a str,
    pub access_expires_at: i64,
    pub refresh_hash: &'a str,
}

pub async fn set_tokens(pool: &SqlitePool, id: &str, tokens: &Tokens<'_>) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE agent_grants SET access_hash = ?, access_expires_at = ?, refresh_hash = ? WHERE id = ?",
        tokens.access_hash,
        tokens.access_expires_at,
        tokens.refresh_hash,
        id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn refresh(
    pool: &SqlitePool,
    refresh_hash: &str,
    client_id: &str,
    tokens: &Tokens<'_>,
) -> sqlx::Result<bool> {
    let refreshed = sqlx::query!(
        "UPDATE agent_grants SET access_hash = ?, access_expires_at = ?, refresh_hash = ?
         WHERE refresh_hash = ? AND client_id = ?",
        tokens.access_hash,
        tokens.access_expires_at,
        tokens.refresh_hash,
        refresh_hash,
        client_id
    )
    .execute(pool)
    .await?;
    Ok(refreshed.rows_affected() == 1)
}

pub async fn revoke(pool: &SqlitePool, token_hash: &str) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM agent_grants WHERE access_hash = ?1 OR refresh_hash = ?1", token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub struct Grant {
    pub user_id: String,
    pub team_id: String,
    pub client_name: String,
}

pub async fn grant(pool: &SqlitePool, access_hash: &str) -> sqlx::Result<Option<Grant>> {
    sqlx::query_as!(
        Grant,
        r#"UPDATE agent_grants SET used_at = unixepoch()
           WHERE access_hash = ? AND access_expires_at > unixepoch() AND EXISTS (
               SELECT 1 FROM team_members m
               WHERE m.team_id = agent_grants.team_id AND m.user_id = agent_grants.user_id)
           RETURNING user_id AS "user_id!", team_id AS "team_id!", client_name AS "client_name!""#,
        access_hash
    )
    .fetch_optional(pool)
    .await
}

#[derive(Serialize)]
pub struct Connected {
    pub id: String,
    pub name: String,
    pub team: String,
    pub used_at: Option<i64>,
    pub created_at: i64,
}

pub async fn connected(pool: &SqlitePool, user_id: &str) -> sqlx::Result<Vec<Connected>> {
    sqlx::query_as!(
        Connected,
        r#"SELECT g.id, g.client_name AS name, t.name AS team, g.used_at, g.created_at
           FROM agent_grants g JOIN teams t ON t.id = g.team_id
           JOIN team_members m ON m.team_id = g.team_id AND m.user_id = g.user_id
           WHERE g.user_id = ? AND g.refresh_hash IS NOT NULL
           ORDER BY g.created_at DESC"#,
        user_id
    )
    .fetch_all(pool)
    .await
}

pub async fn disconnect(pool: &SqlitePool, user_id: &str, id: &str) -> sqlx::Result<bool> {
    let deleted = sqlx::query!("DELETE FROM agent_grants WHERE id = ? AND user_id = ?", id, user_id)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() == 1)
}
