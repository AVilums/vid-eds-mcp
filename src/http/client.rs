//! Synchronous requests to one fixed VID origin. No redirects or ambient proxies.
use std::{io, time::Duration};
use ureq::{Agent, http::Request};

pub struct Reply {
    pub status: u16,
    pub retry_after_secs: Option<u64>,
    pub body: Vec<u8>,
}

pub struct Client {
    origin: String,
    agent: Agent,
}

pub enum Method<'a> {
    Get,
    Delete,
    Post(&'a str),
}

impl Client {
    pub fn new() -> Self {
        Self::at("https://eds.vid.gov.lv".into())
    }

    fn at(origin: String) -> Self {
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(provider.into())
            .build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .max_response_header_size(64 * 1024)
            .max_idle_connections(4)
            .user_agent(concat!(
                env!("CARGO_PKG_NAME"),
                "/",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .new_agent();
        Self { origin, agent }
    }

    pub fn send(
        &self,
        path: &str,
        bearer: Option<&str>,
        method: Method<'_>,
        limit: usize,
    ) -> io::Result<Reply> {
        if !path.starts_with('/')
            || !path
                .bytes()
                .chain(bearer.unwrap_or_default().bytes())
                .all(|b| b.is_ascii_graphic())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut req = Request::builder()
            .uri(format!("{}{path}", self.origin))
            .header("accept", "application/json");
        if let Some(key) = bearer {
            req = req.header("authorization", format!("Bearer {key}"));
        }
        // Never replay a request. VID uses GET to start validation jobs.
        let response = match method {
            Method::Get => self.agent.run(req.body(()).map_err(invalid)?),
            Method::Delete => self
                .agent
                .run(req.method("DELETE").body(()).map_err(invalid)?),
            Method::Post(data) => {
                let post = req
                    .method("POST")
                    .header("content-type", "application/json");
                self.agent.run(post.body(data).map_err(invalid)?)
            }
        };
        let mut reply = response.map_err(transport)?;
        let status = reply.status().as_u16();
        let headers = reply.headers();
        if headers.contains_key("content-length") && headers.contains_key("transfer-encoding") {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut delays = headers.get_all("retry-after").iter();
        let retry_after_secs = match (status, delays.next(), delays.next()) {
            (429, Some(value), None) => value
                .to_str()
                .ok()
                .and_then(|v| retry_after(v, std::time::SystemTime::now())),
            _ => None,
        };
        let body = reply
            .body_mut()
            .with_config()
            .limit(limit as u64)
            .read_to_vec()
            .map_err(transport)?;
        Ok(Reply {
            status,
            retry_after_secs,
            body,
        })
    }
}

fn invalid(_: ureq::http::Error) -> io::Error {
    io::ErrorKind::InvalidInput.into()
}

fn transport(error: ureq::Error) -> io::Error {
    match error {
        ureq::Error::Io(e) => e,
        ureq::Error::Timeout(_) => io::ErrorKind::TimedOut.into(),
        ureq::Error::BodyExceedsLimit(_) | ureq::Error::LargeResponseHeader(..) => {
            io::ErrorKind::FileTooLarge.into()
        }
        ureq::Error::HostNotFound => io::ErrorKind::NotConnected.into(),
        _ => io::ErrorKind::InvalidData.into(),
    }
}

fn retry_after(value: &str, now: std::time::SystemTime) -> Option<u64> {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value.parse().ok();
    }
    let date = chrono::NaiveDateTime::parse_from_str(value, "%a, %d %b %Y %H:%M:%S GMT").ok()?;
    let now = now.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let deadline = u64::try_from(date.and_utc().timestamp()).ok()?;
    deadline.checked_sub(now)
}

#[cfg(test)]
#[path = "../../tests/unit/https.rs"]
mod tests;
