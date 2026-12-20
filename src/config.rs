#[derive(Default)]
pub struct Settings {
    pub validation_enabled: bool,
    pub key: Option<String>,
}

impl Settings {
    pub fn load(path: Option<std::ffi::OsString>) -> Result<Self, &'static str> {
        if let Some(path) = path {
            dotenvy::from_path(path).map_err(|_| "Cannot load the specified environment file")?;
        } else if let Err(e) = dotenvy::from_path(".env")
            && !e.not_found()
        {
            return Err("Cannot load .env");
        }

        Ok(Self {
            validation_enabled: std::env::var("VID_EDS_ENABLE_VALIDATION").as_deref() == Ok("true"),
            key: std::env::var("VID_EDS_KEY").ok(),
        })
    }
}

pub struct HttpConfig {
    pub bind: std::net::SocketAddr,
    pub public_host: Option<String>,
    pub access_key: String,
}

impl HttpConfig {
    pub fn load(settings: &Settings) -> Result<Self, &'static str> {
        let access_key = std::env::var("VID_EDS_ACCESS_KEY").unwrap_or_default();
        if access_key.len() < 32
            || !access_key.bytes().all(|b| b.is_ascii_graphic())
            || settings.key.as_deref().map(str::trim) == Some(access_key.as_str())
        {
            return Err(
                "Set VID_EDS_ACCESS_KEY to a separate random token (32+ printable ASCII characters)",
            );
        }
        let bind = std::env::var("VID_EDS_BIND")
            .unwrap_or_else(|_| "127.0.0.1:8081".into())
            .parse()
            .map_err(|_| "Expected VID_EDS_BIND as IP:port")?;
        let public_host = std::env::var("VID_EDS_PUBLIC_HOST")
            .ok()
            .filter(|h| !h.is_empty());
        if let Some(host) = &public_host
            && !valid_authority(host)
        {
            return Err("Expected VID_EDS_PUBLIC_HOST as hostname or hostname:port");
        }
        Ok(Self {
            bind,
            public_host,
            access_key,
        })
    }
}

pub fn valid_authority(authority: &str) -> bool {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !authority.ends_with(']') => {
            if port.is_empty()
                || !port.bytes().all(|b| b.is_ascii_digit())
                || port.parse::<u16>().is_err()
            {
                return false;
            }
            host
        }
        _ => authority,
    };
    if host.starts_with('[') && host.ends_with(']') {
        return host[1..host.len() - 1]
            .parse::<std::net::Ipv6Addr>()
            .is_ok();
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}
