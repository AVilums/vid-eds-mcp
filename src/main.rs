#![forbid(unsafe_code)]

mod config;
mod eds;
mod http;
mod server;
mod tools;

use crate::{
    config::{HttpConfig, Settings},
    eds::Eds,
};
use std::{error::Error, process::ExitCode};

const HELP: &str = "vid-eds-mcp [--env-file PATH] [command]

  status    Check VID connectivity by listing document states
  serve     Serve MCP at /mcp on VID_EDS_BIND (default 127.0.0.1:8081)

With no command, run MCP over stdio. HTTP requires VID_EDS_ACCESS_KEY.
VID_EDS_KEY is the separate credential for taxpayer data.";

fn main() -> ExitCode {
    if let Err(error) = run() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    let path = if args.next_if(|arg| arg == "--env-file").is_some() {
        Some(args.next().ok_or("Expected a path after --env-file")?)
    } else {
        None
    };
    let command = args
        .next()
        .map(|s| s.into_string().map_err(|_| "Invalid command"))
        .transpose()?;
    if args.next().is_some() {
        return Err("Expected one command. See --help".into());
    }
    match command.as_deref() {
        Some("--help" | "-h" | "help") => println!("{HELP}"),
        Some("--version" | "-V") => println!("vid-eds-mcp {}", env!("CARGO_PKG_VERSION")),
        None | Some("serve" | "status") => {
            if let Some(path) = path {
                dotenvy::from_path(path)
                    .map_err(|_| "Cannot load the specified environment file")?;
            } else if let Err(e) = dotenvy::from_path(".env")
                && !e.not_found()
            {
                return Err("Cannot load .env".into());
            }
            let settings = Settings::load();
            if command.as_deref() == Some("serve") {
                let config = HttpConfig::load(&settings)?;
                server::serve_http(&Eds::new(settings), &config)?;
            } else {
                let eds = Eds::new(settings);
                if command.is_some() {
                    println!(
                        "VID returned {} document states.",
                        eds.list_document_states()?.len()
                    );
                } else {
                    server::serve_stdio(&eds)?;
                }
            }
        }
        _ => return Err("Unknown command. See --help".into()),
    }
    Ok(())
}
