use crate::eds::{Eds, Error, OfficialQuery};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListOfficials {
    #[schemars(length(max = 200))]
    name: Option<String>,
    /// Latvian position title.
    position: Option<String>,
    /// Defaults to true. Use false to include past appointments.
    current_only: Option<bool>,
    /// Zero-based offset. Use next_offset to continue.
    #[schemars(range(min = 0))]
    offset: Option<i32>,
    /// Defaults to 10.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
}

pub(super) fn list_departments(eds: &Eds, _: super::Empty) -> Result<impl Serialize, Error> {
    eds.list_departments()
}

pub(super) fn list_officials(eds: &Eds, input: ListOfficials) -> Result<impl Serialize, Error> {
    let query = OfficialQuery {
        name: input.name,
        position: input.position,
        current_only: input.current_only.unwrap_or(true),
        offset: input.offset.unwrap_or(0),
        limit: input.limit.unwrap_or(10),
    };
    eds.list_officials(query)
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListPositions {
    /// Case-insensitive substring of the Latvian title or code.
    query: Option<String>,
    #[schemars(range(min = 0))]
    offset: Option<i32>,
    /// Defaults to 25.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
}

pub(super) fn list_official_positions(
    eds: &Eds,
    input: ListPositions,
) -> Result<impl Serialize, Error> {
    eds.list_official_positions(
        input.query.as_deref().unwrap_or_default(),
        input.offset.unwrap_or(0),
        input.limit.unwrap_or(25),
    )
}
