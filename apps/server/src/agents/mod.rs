pub mod db;
pub mod http;

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use axum::http::StatusCode;
use axum::http::header::WWW_AUTHENTICATE;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;

use crate::AppState;
use db::Grant;

const DOCUMENT_BYTES: usize = 64 * 1024;

pub type FetchDocument = fn(String) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;

pub async fn grant(state: &AppState, access_token: &str) -> Option<Grant> {
    db::grant(&state.pool, &hash(access_token)).await.ok().flatten()
}

pub fn sign_in_first(state: &AppState) -> Response {
    let metadata = format!("{}/.well-known/oauth-protected-resource/api/tools", state.url);
    let challenge = format!(r#"Bearer resource_metadata="{metadata}""#);
    (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, challenge)]).into_response()
}

fn resource(state: &AppState) -> String {
    format!("{}/api/tools", state.url)
}

fn secret() -> String {
    format!("{:032x}{:032x}", rand::random::<u128>(), rand::random::<u128>())
}

fn hash(secret: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, secret.as_bytes()))
}

pub fn fetch_document(address: String) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> {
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
        let response = client.get(url).send().await.map_err(|_| "it doesn't answer")?;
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

pub fn public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or_else(|| public_v6(v6), public_v4),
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
