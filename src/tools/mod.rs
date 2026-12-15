use crate::eds::Error;
use rmcp::model::{CallToolResult, ContentBlock};

mod catalogue;
mod documents;
mod reports;

fn reply(result: Result<impl serde::Serialize, Error>) -> CallToolResult {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(json) => CallToolResult::structured(json),
            Err(_) => {
                CallToolResult::error(vec![ContentBlock::text("Could not encode EDS result")])
            }
        },
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
    }
}
mod organization;
