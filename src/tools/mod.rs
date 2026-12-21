use crate::{
    config::Settings,
    eds::{Eds, Error},
    mcp::{self, Registry},
};
use serde_json::Value;
mod operations;

pub fn registry(settings: Settings) -> Registry<Eds> {
    Registry::new(Eds::new(settings), operations::TOOLS)
}

fn json_result(output: impl serde::Serialize) -> Result<Value, Error> {
    serde_json::to_value(output)
        .map(mcp::json_result)
        .map_err(|_| Error::InvalidResponse)
}
