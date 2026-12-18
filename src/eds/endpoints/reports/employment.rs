use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, fetch_json},
    endpoints::{validate_date, validate_period},
};
use serde::{Deserialize, Serialize};
use serde_json::Number;

#[derive(Deserialize, Serialize)]
pub struct Dependents {
    #[serde(alias = "Apgadajamie")]
    dependents: Vec<Dependent>,
}

#[derive(Deserialize, Serialize)]
struct Dependent {
    #[serde(alias = "Vards")]
    first_name: Option<String>,
    #[serde(alias = "Uzvards")]
    last_name: Option<String>,
    #[serde(alias = "DatumsNo")]
    valid_from: Option<String>,
    #[serde(alias = "DatumsLidz")]
    valid_until: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct EmployeeWorkPeriods {
    #[serde(alias = "PieprasijumaIzpildesLaiks")]
    generated_at: Option<String>,
    #[serde(alias = "StavoklisUz")]
    as_of: Option<String>,
    #[serde(alias = "RegistracijasNumurs")]
    employer_registration_number: Option<String>,
    #[serde(alias = "Nosaukums")]
    employer_name: Option<String>,
    #[serde(alias = "Darbinieki")]
    employees: Vec<Employee>,
}

#[derive(Deserialize, Serialize)]
struct Employee {
    #[serde(alias = "Darbinieks")]
    name: Option<String>,
    #[serde(alias = "PeriodsNo")]
    period_from: Option<String>,
    #[serde(alias = "PeriodsLidz")]
    period_until: Option<String>,
}

#[derive(Serialize)]
pub struct TaxBookQuery {
    #[serde(rename = "periodsNo")]
    pub period_from: String,
    #[serde(rename = "periodsLidz")]
    pub period_until: Option<String>,
    #[serde(rename = "tikaiIzmainas")]
    pub changes_only: Option<bool>,
    #[serde(rename = "iesniedzejs")]
    pub submitter_code: Option<String>,
    #[serde(rename = "pmnmIzmainas")]
    pub minimum_changes: Option<i32>,
    #[serde(rename = "neattelotAtvieglojumus")]
    pub exclude_prior_reliefs: Option<i32>,
}

#[derive(Deserialize, Serialize)]
pub struct TaxBooks {
    #[serde(alias = "Gramatinas")]
    tax_books: Vec<TaxBook>,
}

#[derive(Deserialize, Serialize)]
struct TaxBook {
    #[serde(alias = "VardsUzvards")]
    name: String,
    #[serde(alias = "Numurs")]
    number: String,
    #[serde(alias = "IzdosanasDatums")]
    issued_at: String,
    #[serde(alias = "DatumsNo")]
    valid_from: String,
    #[serde(alias = "DatumsLidz")]
    valid_until: Option<String>,
    #[serde(alias = "IzmainuDatums")]
    changed_at: String,
    #[serde(alias = "Apgadajamie")]
    dependents: Option<Vec<TaxBookEntry>>,
    #[serde(alias = "Pensijas")]
    pensions: Option<Vec<TaxBookEntry>>,
    #[serde(alias = "PapilduAtvieglojumi")]
    additional_reliefs: Option<Vec<TaxBookEntry>>,
    #[serde(alias = "IinLikmes")]
    income_tax_rates: Option<Vec<TaxBookEntry>>,
    #[serde(alias = "PrognozetaisMinimums")]
    projected_minimum: Option<Vec<TaxBookEntry>>,
}

#[derive(Deserialize, Serialize)]
struct TaxBookEntry {
    #[serde(alias = "Veids")]
    kind: String,
    #[serde(alias = "DatumsNo")]
    valid_from: String,
    #[serde(alias = "DatumsLidz")]
    valid_until: Option<String>,
    #[serde(alias = "IerakstaDatums")]
    recorded_at: String,
    #[serde(alias = "VardsUzvards", skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(alias = "Summa", skip_serializing_if = "Option::is_none")]
    amount: Option<Number>,
}

impl Eds {
    pub fn list_dependents(&self) -> Result<Dependents, Error> {
        fetch_json(
            self.authenticated("reports/dependents")?,
            DEFAULT_JSON_LIMIT,
        )
    }

    pub fn list_employee_work_periods(&self, as_of: &str) -> Result<EmployeeWorkPeriods, Error> {
        validate_date(as_of)?;
        let request = self
            .authenticated("reports/employeeworkperiods")?
            .query(&[("stavoklisUz", as_of)])?;
        fetch_json(request, DEFAULT_JSON_LIMIT)
    }

    pub fn list_tax_books(&self, query: TaxBookQuery) -> Result<TaxBooks, Error> {
        validate_period(&query.period_from, query.period_until.as_deref())?;
        if query
            .submitter_code
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 11)
        {
            return Err(Error::InvalidInput(
                "Use a submitter code of 1–11 characters",
            ));
        }
        if query.minimum_changes.is_some_and(|n| !(0..=2).contains(&n)) {
            return Err(Error::InvalidInput("minimum_changes must be 0, 1 or 2"));
        }
        let request = self.authenticated("reports/taxbooks")?.query(&query)?;
        fetch_json(request, DEFAULT_JSON_LIMIT)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/reports/employment.rs"]
mod tests;
