//! Signing in an agent a person runs outside Weacon, as OAuth has it for MCP clients: the
//! server is its own authorization server, for `/api/tools` alone.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, WWW_AUTHENTICATE};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::db::{self, NewGrant, Tokens, User};
use crate::teams::{membership, refused};
use crate::{ApiError, AppState, now};

const CODE_SECONDS: i64 = 60;
const ACCESS_SECONDS: i64 = 60 * 60;
const DOCUMENT_BYTES: usize = 64 * 1024;

/// Fetches a client's metadata document: `fetch_document`, or a stand-in in tests.
pub type FetchDocument = fn(String) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;

fn resource(state: &AppState) -> String {
    format!("{}/api/tools", state.url)
}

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

/// The answer to a call to `/api/tools` without a token that works, which tells the client where to sign in.
pub fn sign_in_first(state: &AppState) -> Response {
    let metadata = format!(
        "{}/.well-known/oauth-protected-resource/api/tools",
        state.url
    );
    let challenge = format!(r#"Bearer resource_metadata="{metadata}""#);
    (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, challenge)]).into_response()
}

#[derive(Deserialize)]
pub struct Registration {
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
}

/// Dynamic registration, for the agents that can't give a client metadata document yet.
pub async fn register(
    State(state): State<AppState>,
    Json(registration): Json<Registration>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let uris = registration.redirect_uris;
    if uris.is_empty() || !uris.iter().all(|uri| redirect_allowed(uri)) {
        return Err(refused(
            "Each redirect must be https, or http on this computer",
        ));
    }
    let name = registration.client_name.unwrap_or_default();
    let name = name.trim();
    let name = if name.is_empty() { "An agent" } else { name };
    let id = db::register_agent_client(&state.pool, name, &uris).await?;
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

fn redirect_allowed(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|url| url.scheme() == "https" || on_this_computer(&url))
}

fn on_this_computer(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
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

/// A client's name, once its request to be let in has been checked.
async fn checked_client(state: &AppState, asked: &Authorize) -> Result<String, ApiError> {
    if asked.response_type != "code"
        || asked.code_challenge_method != "S256"
        || asked.code_challenge.is_empty()
    {
        return Err(refused(
            "The agent must ask for a code with a PKCE challenge in S256",
        ));
    }
    if asked
        .resource
        .as_ref()
        .is_some_and(|asked| *asked != resource(state))
    {
        return Err(refused(
            "The agent asked for another resource than Weacon's tools",
        ));
    }
    let (name, redirects) = client(state, &asked.client_id).await?;
    if !redirects
        .iter()
        .any(|listed| same_redirect(listed, &asked.redirect_uri))
    {
        return Err(refused(
            "The agent asked to be answered at an address it doesn't list",
        ));
    }
    Ok(name)
}

/// The client's name and the redirects it lists, from its metadata document or from its registration.
async fn client(state: &AppState, client_id: &str) -> Result<(String, Vec<String>), ApiError> {
    if !client_id.starts_with("https://") && !client_id.starts_with("http://") {
        let registered = db::agent_client(&state.pool, client_id).await?;
        let registered = registered.ok_or_else(|| refused("This agent isn't known to Weacon"))?;
        return Ok((registered.name, registered.redirect_uris.0));
    }
    let document = (state.client_documents)(client_id.to_owned()).await;
    let document = document
        .map_err(|why| refused(format!("The agent's client document can't be read: {why}")))?;
    let document: Value = serde_json::from_str(&document).unwrap_or_default();
    if document["client_id"] != client_id {
        return Err(refused("The agent's client document is for another client"));
    }
    let name = document["client_name"]
        .as_str()
        .unwrap_or("An agent")
        .to_owned();
    let redirects = serde_json::from_value(document["redirect_uris"].clone()).unwrap_or_default();
    Ok((name, redirects))
}

/// Whether the address a code goes to is the one listed, where one on the person's own computer may be on any port.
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

/// What the Allow page shows: which agent asks, and the teams it could work in.
pub async fn ask(
    State(state): State<AppState>,
    user: User,
    Query(asked): Query<Authorize>,
) -> Result<Json<Value>, ApiError> {
    let client = checked_client(&state, &asked).await?;
    Ok(Json(json!({"client": client, "teams": user.teams})))
}

#[derive(Deserialize)]
pub struct Answer {
    team_id: String,
    allow: bool,
}

/// The person's answer, and where the browser goes next: back to the agent, with a code or a refusal.
pub async fn answer(
    State(state): State<AppState>,
    user: User,
    Query(asked): Query<Authorize>,
    Json(answer): Json<Answer>,
) -> Result<Json<Value>, ApiError> {
    let client_name = checked_client(&state, &asked).await?;
    membership(&user, &answer.team_id)?;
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
        db::grant_code(&state.pool, &grant, now() + CODE_SECONDS).await?;
        answered = vec![("code", code)];
    }
    if let Some(asked_state) = asked.state {
        answered.push(("state", asked_state));
    }
    answered.push(("iss", state.url.clone()));
    let mut redirect = Url::parse(&asked.redirect_uri).map_err(|_| refused("Not an address"))?;
    redirect.query_pairs_mut().extend_pairs(answered);
    Ok(Json(json!({"redirect": redirect.as_str()})))
}

#[derive(Deserialize)]
pub struct TokenRequest {
    grant_type: String,
    client_id: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
}

pub async fn token(State(state): State<AppState>, Form(request): Form<TokenRequest>) -> Response {
    let (access, refresh) = (secret(), secret());
    let tokens = Tokens {
        access_hash: &hash(&access),
        access_expires_at: now() + ACCESS_SECONDS,
        refresh_hash: &hash(&refresh),
    };
    let given = |value: &Option<String>| value.clone().unwrap_or_default();
    let traded = match request.grant_type.as_str() {
        "authorization_code" => {
            let grant = db::take_code(&state.pool, &hash(&given(&request.code))).await;
            match grant {
                Ok(Some(grant))
                    if grant.client_id == given(&request.client_id)
                        && grant.redirect_uri == given(&request.redirect_uri)
                        && challenge_of(&given(&request.code_verifier)) == grant.code_challenge =>
                {
                    db::set_grant_tokens(&state.pool, &grant.id, &tokens)
                        .await
                        .is_ok()
                }
                _ => false,
            }
        }
        "refresh_token" => {
            let (ended, client_id) = (
                hash(&given(&request.refresh_token)),
                given(&request.client_id),
            );
            let refreshed = db::refresh_grant(&state.pool, &ended, &client_id, &tokens);
            refreshed.await.unwrap_or(false)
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

fn token_error(error: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": error}))).into_response()
}

#[derive(Deserialize)]
pub struct Revoke {
    token: String,
}

pub async fn revoke(
    State(state): State<AppState>,
    Form(revoke): Form<Revoke>,
) -> Result<StatusCode, ApiError> {
    db::revoke_grant(&state.pool, &hash(&revoke.token)).await?;
    Ok(StatusCode::OK)
}

/// The agents the person let in, for "Connect your agent".
pub async fn connected(
    State(state): State<AppState>,
    user: User,
) -> Result<Json<Vec<db::ConnectedAgent>>, ApiError> {
    Ok(Json(db::connected_agents(&state.pool, &user.id).await?))
}

pub async fn disconnect(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    match db::disconnect_agent(&state.pool, &user.id, &id).await? {
        true => Ok(StatusCode::NO_CONTENT),
        false => Err(crate::not_found()),
    }
}

/// The grant an access token opens, if any.
pub async fn grant(state: &AppState, access_token: &str) -> Option<db::Grant> {
    db::grant_by_access(&state.pool, &hash(access_token))
        .await
        .ok()
        .flatten()
}

fn secret() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}

fn hash(secret: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, secret.as_bytes()))
}

fn challenge_of(verifier: &str) -> String {
    hash(verifier)
}

/// Fetches a client's metadata document over https, from a public address only, following no redirect.
pub fn fetch_document(
    address: String,
) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> {
    Box::pin(async move {
        let url = Url::parse(&address).map_err(|_| "it isn't an address".to_owned())?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return Err("it must be on https".into());
        }
        let host = url.host_str().ok_or("it has no host")?.to_owned();
        let port = url.port_or_known_default().unwrap_or(443);
        let lookup = tokio::net::lookup_host((host.trim_matches(['[', ']']), port)).await;
        let addresses: Vec<SocketAddr> = lookup.map_err(|_| "its host isn't found")?.collect();
        if addresses.is_empty() || !addresses.iter().all(|address| public(address.ip())) {
            return Err("its host isn't a public address".into());
        }
        let client = reqwest::Client::builder()
            .resolve(&host, addresses[0])
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|error| error.to_string())?;
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|_| "it doesn't answer")?;
        if response.status() != StatusCode::OK {
            return Err(format!("it answers {}", response.status()));
        }
        let body = response.bytes().await.map_err(|_| "it was cut off")?;
        if body.len() > DOCUMENT_BYTES {
            return Err("it is too long".into());
        }
        Ok(String::from_utf8_lossy(&body).into_owned())
    })
}

/// Whether an address is on the public internet, and not this computer, a private network or any other special-use range.
pub fn public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => public_v4(v4),
            None => public_v6(v6),
        },
    }
}

fn public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 88 && c == 99)
        || (a == 192 && b == 168)
        || (a == 198 && (18..20).contains(&b))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn public_v6(address: Ipv6Addr) -> bool {
    let [first, second, ..] = address.segments();
    let global_unicast = first & 0xe000 == 0x2000;
    // 6to4, Teredo and the rest of 2001::/23, and documentation.
    let special = first == 0x2002 || (first == 0x2001 && (second < 0x0200 || second == 0x0db8));
    global_unicast && !special
}
