//! Stateless Streamable HTTP. Each POST has at most one JSON response.
use crate::{
    config::{HttpConfig, valid_authority},
    eds::Eds,
    http::{self, Request, Response},
    mcp::protocol,
};
use std::{io, net::TcpListener};
use subtle::ConstantTimeEq;

fn allowed_host(host: &str, config: &HttpConfig) -> bool {
    if !valid_authority(host) {
        return false;
    }
    let name = if host.ends_with(']') {
        host
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    name.eq_ignore_ascii_case("localhost")
        || matches!(name, "127.0.0.1" | "[::1]")
        || config
            .public_host
            .as_ref()
            .is_some_and(|h| host.eq_ignore_ascii_case(h))
}

fn endpoint(eds: &Eds, config: &HttpConfig, request: &Request) -> Response {
    if request.target.split('?').next() != Some("/mcp") {
        return Response::empty(404);
    }
    let Some(host) = request.header("host").filter(|h| allowed_host(h, config)) else {
        return Response::empty(403);
    };
    if let Some(origin) = request.header("origin") {
        let same_origin = origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
            .is_some_and(|authority| authority.eq_ignore_ascii_case(host));
        if !same_origin {
            return Response::empty(403);
        }
    }
    let bearer = request
        .header("authorization")
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map_or("", |(_, token)| token);
    if !bool::from(bearer.as_bytes().ct_eq(config.access_key.as_bytes())) {
        return Response::empty(401).with("www-authenticate", "Bearer");
    }
    if request.method != "POST" {
        return Response::empty(405).with("allow", "POST");
    }
    if !request
        .header("content-type")
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
    {
        return Response::empty(415);
    }
    if let Some(version) = request.header("mcp-protocol-version")
        && !protocol::VERSIONS.contains(&version)
    {
        return Response::empty(400);
    }
    match protocol::respond(eds, &request.body) {
        Some(reply) => Response::json(200, reply),
        None => Response::empty(202),
    }
}

pub fn serve_http(eds: &Eds, config: &HttpConfig) -> io::Result<()> {
    let listener = TcpListener::bind(config.bind)?;
    eprintln!("Serving MCP on {}", listener.local_addr()?);
    http::serve(listener, &|request| endpoint(eds, config, request))
}
