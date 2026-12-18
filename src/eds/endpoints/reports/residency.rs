use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, fetch_json},
    endpoints::validate_period,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct ResidencyCertificates {
    #[serde(alias = "RezidentaApliecibas")]
    certificates: Vec<ResidencyCertificate>,
}

#[derive(Deserialize, Serialize)]
struct ResidencyCertificate {
    #[serde(alias = "Nosaukums")]
    name: Option<String>,
    #[serde(alias = "IenakumuVeids")]
    income_type: Option<String>,
    #[serde(alias = "RezidencesValsts")]
    country: Option<String>,
    #[serde(alias = "DatumsNo")]
    valid_from: Option<String>,
    #[serde(alias = "DatumsLidz")]
    valid_until: Option<String>,
}

impl Eds {
    pub fn list_residency_certificates(
        &self,
        from: &str,
        until: &str,
    ) -> Result<ResidencyCertificates, Error> {
        validate_period(from, Some(until))?;
        let request = self
            .authenticated("reports/certificatesofresidency")?
            .query(&[("periodsNo", from), ("periodsLidz", until)])?;
        fetch_json(request, DEFAULT_JSON_LIMIT)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/reports/residency.rs"]
mod tests;
