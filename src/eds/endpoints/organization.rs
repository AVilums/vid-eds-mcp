use super::{default_limit, deserialize_limit, deserialize_offset};
use crate::eds::{Eds, Error};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Department {
    #[serde(alias = "Nosaukums")]
    name: String,
    #[serde(alias = "RegNr")]
    registration_number: String,
    #[serde(alias = "Datums")]
    registered_at: Option<String>,
    #[serde(alias = "Veids")]
    type_code: i32,
    #[serde(alias = "VeidsTeksts")]
    department_type: Option<String>,
    #[serde(alias = "Adrese")]
    address: Option<String>,
    #[serde(alias = "AdresesSaistiba")]
    address_relationship_code: Option<i32>,
    #[serde(alias = "AdresesSaistibaTeksts")]
    address_relationship: Option<String>,
}

#[derive(Serialize)]
pub struct Departments {
    departments: Vec<Department>,
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ListOfficials")]
pub struct OfficialQuery {
    #[schemars(length(max = 200))]
    #[serde(rename(serialize = "vardsUzvards"))]
    name: Option<String>,
    /// Latvian position title.
    #[serde(rename(serialize = "amats"))]
    position: Option<String>,
    /// Personal identity code for filtering only. Omitted from results.
    #[schemars(length(min = 1, max = 11))]
    #[serde(rename(serialize = "personasKods"))]
    personal_code: Option<String>,
    /// Earliest appointment start date (YYYY-MM-DD).
    #[serde(rename(serialize = "datumsNoIntervalsNo"))]
    started_from: Option<String>,
    /// Latest appointment start date (YYYY-MM-DD).
    #[serde(rename(serialize = "datumsNoIntervalsLidz"))]
    started_until: Option<String>,
    /// Earliest appointment end date (YYYY-MM-DD).
    #[serde(rename(serialize = "datumsLidzIntervalsNo"))]
    ended_from: Option<String>,
    /// Latest appointment end date (YYYY-MM-DD).
    #[serde(rename(serialize = "datumsLidzIntervalsLidz"))]
    ended_until: Option<String>,
    /// Filter by civil servant status.
    #[serde(rename(serialize = "ierednis"))]
    civil_servant: Option<bool>,
    /// Filter by temporary substitution status.
    #[serde(rename(serialize = "aizvieto"))]
    acting: Option<bool>,
    /// Defaults to true. Use false to include past appointments.
    #[serde(rename(serialize = "aktuals"))]
    #[serde(
        default = "default_current_only",
        deserialize_with = "deserialize_current_only"
    )]
    #[schemars(!default, with = "Option<bool>")]
    current_only: bool,
    /// Zero-based offset. Use next_offset to continue.
    #[schemars(!default, with = "Option<i32>", range(min = 0))]
    #[serde(rename(serialize = "izlaistIerakstus"))]
    #[serde(default, deserialize_with = "deserialize_offset")]
    offset: i32,
    /// Defaults to 10.
    #[schemars(!default, with = "Option<i32>", range(min = 1, max = 100))]
    #[serde(rename(serialize = "atgrieztIerakstus"))]
    #[serde(default = "default_limit", deserialize_with = "deserialize_limit")]
    limit: i32,
}

fn default_current_only() -> bool {
    true
}

fn deserialize_current_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(d)?.unwrap_or(default_current_only()))
}

impl OfficialQuery {
    fn validate(&self) -> Result<(), Error> {
        super::validate_page(self.offset, self.limit)?;
        if self.name.as_ref().is_some_and(|s| s.chars().count() > 200) {
            return Err(Error::InvalidInput(
                "Official name must be at most 200 characters",
            ));
        }
        super::validate_optional_text(
            self.personal_code.as_deref(),
            11,
            "Provide 1–11 characters or omit personal_code",
        )?;
        super::validate_date_range(
            self.started_from.as_deref(),
            self.started_until.as_deref(),
            "started_from must be on or before started_until",
        )?;
        super::validate_date_range(
            self.ended_from.as_deref(),
            self.ended_until.as_deref(),
            "ended_from must be on or before ended_until",
        )
    }
}

#[derive(Deserialize, Serialize)]
struct Official {
    #[serde(alias = "VardsUzvards")]
    name: String,
    #[serde(alias = "AmataKods")]
    position_code: String,
    #[serde(alias = "AmataNosaukums")]
    position: String,
    #[serde(alias = "DatumsNo")]
    started_at: String,
    #[serde(alias = "DatumsLidz")]
    ended_at: Option<String>,
    #[serde(alias = "Ierednis")]
    civil_servant: Option<bool>,
    #[serde(alias = "Aizvieto")]
    acting: Option<bool>,
}

#[derive(Serialize)]
pub struct Officials {
    officials: Vec<Official>,
    next_offset: Option<i32>,
}

impl Eds {
    pub fn list_departments(&self) -> Result<Departments, Error> {
        let departments = self.authenticated("departments")?.json()?;
        Ok(Departments { departments })
    }

    pub fn list_officials(&self, query: OfficialQuery) -> Result<Officials, Error> {
        query.validate()?;
        let officials: Vec<Official> = self.authenticated("officials")?.query(&query)?.json()?;
        Ok(Officials {
            next_offset: super::next_offset(officials.len(), query.offset, query.limit)?,
            officials,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct Position {
    #[serde(alias = "Key")]
    code: String,
    #[serde(alias = "Value")]
    title: String,
}

#[derive(Serialize)]
pub struct Positions {
    positions: Vec<Position>,
    total: usize,
    next_offset: Option<usize>,
}

impl Eds {
    pub fn list_official_positions(
        &self,
        query: &str,
        offset: i32,
        limit: i32,
    ) -> Result<Positions, Error> {
        super::validate_page(offset, limit)?;
        let mut positions: Vec<Position> = self.authenticated("officials/positions")?.json()?;
        let query = query.trim().to_lowercase();
        if !query.is_empty() {
            positions.retain(|p| {
                p.title.to_lowercase().contains(&query) || p.code.to_lowercase().contains(&query)
            });
        }
        let total = positions.len();
        let end = (offset + limit) as usize;
        let positions = positions
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect();
        Ok(Positions {
            positions,
            total,
            next_offset: (end < total).then_some(end),
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/organization.rs"]
mod tests;
