use crate::eds::{Eds, Error, OfficialQuery};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListOfficials {
    #[schemars(length(max = 200))]
    name: Option<String>,
    /// Latvian position title.
    position: Option<String>,
    /// Personal identity code for filtering only. Omitted from results.
    #[schemars(length(min = 1, max = 11))]
    personal_code: Option<String>,
    /// Earliest appointment start date (YYYY-MM-DD).
    started_from: Option<String>,
    /// Latest appointment start date (YYYY-MM-DD).
    started_until: Option<String>,
    /// Earliest appointment end date (YYYY-MM-DD).
    ended_from: Option<String>,
    /// Latest appointment end date (YYYY-MM-DD).
    ended_until: Option<String>,
    /// Filter by civil servant status.
    civil_servant: Option<bool>,
    /// Filter by temporary substitution status.
    acting: Option<bool>,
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
        personal_code: input.personal_code,
        started_from: input.started_from,
        started_until: input.started_until,
        ended_from: input.ended_from,
        ended_until: input.ended_until,
        civil_servant: input.civil_servant,
        acting: input.acting,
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
