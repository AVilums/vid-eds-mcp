#![forbid(unsafe_code)]

mod config;
mod eds;
mod http;
mod mcp;
mod swagger;
mod tools;

use crate::{config::Settings, eds::Eds, mcp::HttpConfig};
use std::{error::Error, process::ExitCode};

const NAME: &str = env!("CARGO_PKG_NAME");
const HELP: &str = "[--env-file PATH] [command]

  status    Check VID connectivity by listing document states
  serve     Serve MCP at /mcp on VID_EDS_BIND (default 127.0.0.1:8081)

Use --env-file PATH to load a file. Existing environment variables take precedence.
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
        Some("--help" | "-h" | "help") => println!("{NAME} {HELP}"),
        Some("--version" | "-V") => println!("{NAME} {}", env!("CARGO_PKG_VERSION")),
        None => mcp::serve_stdio(&tools::registry(Settings::load(path)?))?,
        Some("serve") => {
            let settings = Settings::load(path)?;
            let config = HttpConfig::load(&settings)?;
            mcp::serve_http(&tools::registry(settings), &config)?;
        }
        Some("status") => {
            let eds = Eds::new(Settings::load(path)?);
            println!(
                "VID returned {} document states.",
                eds.document_state_count()?
            );
        }
        _ => return Err("Unknown command. See --help".into()),
    }
    Ok(())
}
