use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};

use super::db::{self, NewGrant, Tokens};
use super::{hash, resource, secret};
use crate::accounts::db::User;
use crate::error::{ApiError, Result};
use crate::{AppState, now};

const CODE_SECONDS: i64 = 60;
const ACCESS_SECONDS: i64 = 60 * 60;

pub async fn protected_resource(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "resource": resource(&state),
        "authorization_servers": [state.url],
        "bearer_methods_supported": ["header"],
    }))
}

pub async fn authorization_server(State(state): State<AppState>) -> Json<Value> {
    let url = &state.url;
    Json(json!({
        "issuer": url,
        "authorization_endpoint": format!("{url}/oauth/authorize"),
        "token_endpoint": format!("{url}/api/oauth/token"),
        "revocation_endpoint": format!("{url}/api/oauth/revoke"),
        "registration_endpoint": format!("{url}/api/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    }))
}

#[derive(Deserialize)]
pub struct Registration {
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
}

pub async fn register(
    State(state): State<AppState>,
    Json(registration): Json<Registration>,
) -> Result<(StatusCode, Json<Value>)> {
    let uris = registration.redirect_uris;
    if uris.is_empty() || !uris.iter().all(|uri| redirect_allowed(uri)) {
        return Err(ApiError::invalid("Each redirect must be https, or http on this computer"));
    }
    let name = registration.client_name.unwrap_or_default();
    let name = Some(name.trim()).filter(|name| !name.is_empty()).unwrap_or("An agent");
    let id = db::register_client(&state.pool, name, &uris).await?;
    let registered = json!({
        "client_id": id,
        "client_name": name,
        "redirect_uris": uris,
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    Ok((StatusCode::CREATED, Json(registered)))
}

#[derive(Deserialize)]
pub struct Authorize {
    client_id: String,
    redirect_uri: String,
    response_type: String,
    code_challenge: String,
    code_challenge_method: String,
    state: Option<String>,
    resource: Option<String>,
}

pub async fn ask(
    State(state): State<AppState>,
    user: User,
    Query(asked): Query<Authorize>,
) -> Result<Json<Value>> {
    let client = checked_client(&state, &asked).await?;
    Ok(Json(json!({"client": client, "teams": user.teams})))
}

#[derive(Deserialize)]
pub struct Answer {
    team_id: String,
    allow: bool,
}

pub async fn answer(
    State(state): State<AppState>,
    user: User,
    Query(asked): Query<Authorize>,
    Json(answer): Json<Answer>,
) -> Result<Json<Value>> {
    let client_name = checked_client(&state, &asked).await?;
    user.member_of(&answer.team_id)?;
    let mut answered = vec![("error", "access_denied".to_owned())];
    if answer.allow {
        let code = secret();
        let grant = NewGrant {
            user_id: &user.id,
            team_id: &answer.team_id,
            client_id: &asked.client_id,
            client_name: &client_name,
            code_hash: &hash(&code),
            code_challenge: &asked.code_challenge,
            redirect_uri: &asked.redirect_uri,
        };
        db::create_code(&state.pool, &grant, now() + CODE_SECONDS).await?;
        answered = vec![("code", code)];
    }
    answered.extend(asked.state.map(|asked_state| ("state", asked_state)));
    answered.push(("iss", state.url.clone()));
    let mut redirect = Url::parse(&asked.redirect_uri).map_err(|_| ApiError::invalid("Not an address"))?;
    redirect.query_pairs_mut().extend_pairs(answered);
    Ok(Json(json!({"redirect": redirect.as_str()})))
}

#[derive(Deserialize)]
pub struct TokenRequest {
    grant_type: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    code_verifier: String,
    #[serde(default)]
    refresh_token: String,
}

pub async fn token(State(state): State<AppState>, Form(request): Form<TokenRequest>) -> Response {
    let (access, refresh) = (secret(), secret());
    let tokens = Tokens {
        access_hash: &hash(&access),
        access_expires_at: now() + ACCESS_SECONDS,
        refresh_hash: &hash(&refresh),
    };
    let traded = match request.grant_type.as_str() {
        "authorization_code" => match db::take_code(&state.pool, &hash(&request.code)).await {
            Ok(Some(grant))
                if grant.client_id == request.client_id
                    && grant.redirect_uri == request.redirect_uri
                    && hash(&request.code_verifier) == grant.code_challenge =>
            {
                db::set_tokens(&state.pool, &grant.id, &tokens).await.is_ok()
            }
            _ => false,
        },
        "refresh_token" => {
            let ended = hash(&request.refresh_token);
            db::refresh(&state.pool, &ended, &request.client_id, &tokens).await.unwrap_or(false)
        }
        _ => return token_error("unsupported_grant_type"),
    };
    if !traded {
        return token_error("invalid_grant");
    }
    let answer = json!({
        "access_token": access,
        "token_type": "Bearer",
        "expires_in": ACCESS_SECONDS,
        "refresh_token": refresh,
    });
    ([(CACHE_CONTROL, "no-store")], Json(answer)).into_response()
}

#[derive(Deserialize)]
pub struct Revoke {
    token: String,
}

pub async fn revoke(State(state): State<AppState>, Form(revoke): Form<Revoke>) -> Result<StatusCode> {
    db::revoke(&state.pool, &hash(&revoke.token)).await?;
    Ok(StatusCode::OK)
}

pub async fn list_agents(State(state): State<AppState>, user: User) -> Result<Json<Vec<db::Connected>>> {
    Ok(Json(db::connected(&state.pool, &user.id).await?))
}

pub async fn disconnect_agent(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    match db::disconnect(&state.pool, &user.id, &id).await? {
        true => Ok(StatusCode::NO_CONTENT),
        false => Err(ApiError::not_found()),
    }
}

fn token_error(error: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": error}))).into_response()
}

async fn checked_client(state: &AppState, asked: &Authorize) -> Result<String> {
    if asked.response_type != "code"
        || asked.code_challenge_method != "S256"
        || asked.code_challenge.is_empty()
    {
        return Err(ApiError::invalid("The agent must ask for a code with a PKCE challenge in S256"));
    }
    if asked.resource.as_ref().is_some_and(|asked| *asked != resource(state)) {
        return Err(ApiError::invalid("The agent asked for another resource than Weacon's tools"));
    }
    let (name, redirects) = client(state, &asked.client_id).await?;
    if !redirects.iter().any(|listed| same_redirect(listed, &asked.redirect_uri)) {
        return Err(ApiError::invalid("The agent asked to be answered at an address it doesn't list"));
    }
    Ok(name)
}

async fn client(state: &AppState, client_id: &str) -> Result<(String, Vec<String>)> {
    if !client_id.starts_with("https://") && !client_id.starts_with("http://") {
        let registered = db::client(&state.pool, client_id).await?;
        let registered = registered.ok_or_else(|| ApiError::invalid("This agent isn't known to Weacon"))?;
        return Ok((registered.name, registered.redirect_uris.0));
    }
    let document = (state.client_documents)(client_id.to_owned()).await;
    let document = document
        .map_err(|why| ApiError::invalid(format!("The agent's client document can't be read: {why}")))?;
    let document: Value = serde_json::from_str(&document).unwrap_or_default();
    if document["client_id"] != client_id {
        return Err(ApiError::invalid("The agent's client document is for another client"));
    }
    let name = document["client_name"].as_str().unwrap_or("An agent").to_owned();
    let redirects = serde_json::from_value(document["redirect_uris"].clone()).unwrap_or_default();
    Ok((name, redirects))
}

fn redirect_allowed(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|url| url.scheme() == "https" || on_this_computer(&url))
}

fn on_this_computer(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn same_redirect(listed: &str, asked: &str) -> bool {
    let (Ok(mut listed), Ok(mut asked)) = (Url::parse(listed), Url::parse(asked)) else {
        return false;
    };
    if on_this_computer(&listed) && on_this_computer(&asked) {
        listed.set_port(None).ok();
        asked.set_port(None).ok();
    }
    listed == asked
}
