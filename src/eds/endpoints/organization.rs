use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, fetch_json},
};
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

#[derive(Serialize)]
pub struct OfficialQuery {
    #[serde(rename = "vardsUzvards")]
    pub name: Option<String>,
    #[serde(rename = "amats")]
    pub position: Option<String>,
    #[serde(rename = "personasKods")]
    pub personal_code: Option<String>,
    #[serde(rename = "datumsNoIntervalsNo")]
    pub started_from: Option<String>,
    #[serde(rename = "datumsNoIntervalsLidz")]
    pub started_until: Option<String>,
    #[serde(rename = "datumsLidzIntervalsNo")]
    pub ended_from: Option<String>,
    #[serde(rename = "datumsLidzIntervalsLidz")]
    pub ended_until: Option<String>,
    #[serde(rename = "ierednis")]
    pub civil_servant: Option<bool>,
    #[serde(rename = "aizvieto")]
    pub acting: Option<bool>,
    #[serde(rename = "aktuals")]
    pub current_only: bool,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
}

impl OfficialQuery {
    fn validate(&self) -> Result<(), Error> {
        super::validate_page(self.offset, self.limit)?;
        if self.name.as_ref().is_some_and(|s| s.chars().count() > 200) {
            return Err(Error::InvalidInput(
                "Official name must be at most 200 characters",
            ));
        }
        if self
            .personal_code
            .as_deref()
            .is_some_and(|code| code.trim().is_empty() || code.chars().count() > 11)
        {
            return Err(Error::InvalidInput(
                "Provide 1–11 characters or omit personal_code",
            ));
        }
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
        let departments = fetch_json(self.authenticated("departments")?, DEFAULT_JSON_LIMIT)?;
        Ok(Departments { departments })
    }

    pub fn list_officials(&self, query: OfficialQuery) -> Result<Officials, Error> {
        query.validate()?;
        let request = self.authenticated("officials")?.query(&query)?;
        let officials: Vec<Official> = fetch_json(request, DEFAULT_JSON_LIMIT)?;
        if officials.len() > query.limit as usize {
            return Err(Error::InvalidResponse);
        }
        let next_offset =
            (officials.len() == query.limit as usize).then(|| query.offset + query.limit);
        Ok(Officials {
            officials,
            next_offset,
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
        let mut positions: Vec<Position> = fetch_json(
            self.authenticated("officials/positions")?,
            DEFAULT_JSON_LIMIT,
        )?;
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
