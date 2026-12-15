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
    #[serde(rename = "aktuals")]
    pub current_only: bool,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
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
    pub async fn list_departments(&self) -> Result<Departments, Error> {
        let departments =
            fetch_json(self.authenticated("departments")?, DEFAULT_JSON_LIMIT).await?;
        Ok(Departments { departments })
    }

    pub async fn list_officials(&self, query: OfficialQuery) -> Result<Officials, Error> {
        if !(1..=100).contains(&query.limit)
            || query.offset < 0
            || query.offset.checked_add(query.limit).is_none()
        {
            return Err(Error::InvalidInput(
                "Use limit 1–100 and a nonnegative offset within the EDS page range",
            ));
        }
        if query.name.as_ref().is_some_and(|s| s.chars().count() > 200) {
            return Err(Error::InvalidInput(
                "Official name must be at most 200 characters",
            ));
        }
        let request = self.authenticated("officials")?.query(&query);
        let officials: Vec<Official> = fetch_json(request, DEFAULT_JSON_LIMIT).await?;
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
