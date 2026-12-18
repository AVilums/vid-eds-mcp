use crate::eds::{Eds, Error};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::mcp::tools) struct Period {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// End date in YYYY-MM-DD format.
    period_until: String,
}

pub(in crate::mcp::tools) fn list_residency_certificates(
    eds: &Eds,
    input: Period,
) -> Result<impl Serialize, Error> {
    eds.list_residency_certificates(&input.period_from, &input.period_until)
}
