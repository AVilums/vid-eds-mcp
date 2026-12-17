use crate::eds::{Eds, Error};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    query: Option<String>,
    offset: Option<usize>,
}

pub(super) fn list_get_operations(eds: &Eds, input: Search) -> Result<impl Serialize, Error> {
    eds.list_get_operations(
        input.query.as_deref().unwrap_or_default(),
        input.offset.unwrap_or_default(),
    )
}
