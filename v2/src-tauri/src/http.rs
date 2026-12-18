//! One small blocking HTTP helper shared by the providers.
//!
//! This replaces shelling out to `curl`, which put API keys and bearer tokens in argv where
//! any local user could read them with `ps`. Headers and body now stay in this process.

use std::sync::OnceLock;
use std::time::Duration;

#[derive(Debug)]
pub enum HttpError {
    Timeout,
    Transport(String),
}

pub struct Response {
    pub status: u16,
    pub body: String,
}

/// One agent for every POST, so connections (TCP + TLS) are pooled across fixes instead of
/// handshaking each time. It has no timeout of its own; each request sets its own.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| ureq::Agent::config_builder().http_status_as_error(false).build().into())
}

/// POST a body and return the status and text, whatever the status is.
///
/// Non-2xx is *not* an error here: callers map 401/429 and provider error bodies themselves.
pub fn post(
    url: &str,
    headers: &[(&str, &str)],
    content_type: &str,
    body: &str,
    timeout: Duration,
) -> Result<Response, HttpError> {
    let mut req = agent().post(url).config().timeout_global(Some(timeout)).build().header("content-type", content_type);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }

    let mut resp = req.send(body.as_bytes()).map_err(map_err)?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(map_err)?;
    Ok(Response { status, body })
}

/// GET a URL and return the status and text, whatever the status is.
pub fn get(url: &str, timeout: Duration) -> Result<Response, HttpError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(map_err)?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(map_err)?;
    Ok(Response { status, body })
}

fn map_err(e: ureq::Error) -> HttpError {
    match e {
        ureq::Error::Timeout(_) => HttpError::Timeout,
        other => HttpError::Transport(other.to_string()),
    }
}
