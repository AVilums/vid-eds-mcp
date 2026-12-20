use crate::eds::{
    Eds, Error,
    endpoints::{next_offset, validate_optional_text, validate_page, validate_period},
};
use serde::{Deserialize, Serialize};
use serde_json::Number;

#[derive(Serialize)]
pub struct TaxiQuery {
    #[serde(rename = "periodsNo")]
    pub period_from: String,
    #[serde(rename = "periodsLidz")]
    pub period_until: String,
    #[serde(rename = "parSevi")]
    pub own_records: Option<bool>,
    #[serde(rename = "parvadatajaRegNr")]
    pub carrier_number: Option<String>,
    #[serde(rename = "autovaditajaPersonasKods")]
    pub driver_code: Option<String>,
    #[serde(rename = "transportlidzeklaNr")]
    pub vehicle_number: Option<String>,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
}

#[derive(Deserialize, Serialize)]
pub struct TaxiPage {
    #[serde(alias = "Parvadajumi")]
    carriages: Vec<Carriage>,
    #[serde(skip_deserializing)]
    next_offset: Option<i32>,
}

#[derive(Deserialize, Serialize)]
struct Carriage {
    #[serde(alias = "ParvadatajaRegNr")]
    carrier_number: Option<String>,
    #[serde(alias = "TransportlidzeklaNr")]
    vehicle_number: Option<String>,
    #[serde(alias = "SakumaLaiks")]
    started_at: Option<String>,
    #[serde(alias = "BeiguLaiks")]
    ended_at: Option<String>,
    #[serde(alias = "Attalums")]
    distance_km: Option<Number>,
    #[serde(alias = "BrauksanasMaksa")]
    fare: Option<Number>,
    #[serde(alias = "NorekinuVeids")]
    payment_code: Option<String>,
    #[serde(alias = "NorekinuVeidsTeksts")]
    payment_method: Option<String>,
    #[serde(alias = "SasijasNumurs")]
    meter_chassis_number: Option<String>,
    #[serde(alias = "AbsolutaSummatoraStavoklis")]
    meter_total: Option<Number>,
    #[serde(alias = "Komisija")]
    commission: Option<Number>,
    #[serde(alias = "Izveidots")]
    created_at: Option<String>,
}

impl Eds {
    pub fn list_taxi_carriages(&self, query: TaxiQuery) -> Result<TaxiPage, Error> {
        validate_period(&query.period_from, Some(&query.period_until))?;
        validate_page(query.offset, query.limit)?;
        validate_optional_text(
            query.carrier_number.as_deref(),
            11,
            "Use a carrier number of 1–11 characters",
        )?;
        validate_optional_text(
            query.driver_code.as_deref(),
            25,
            "Use a driver code of 1–25 characters",
        )?;
        validate_optional_text(
            query.vehicle_number.as_deref(),
            12,
            "Use a vehicle number of 1–12 characters",
        )?;
        let mut page: TaxiPage = self
            .authenticated("reports/taxicarriages")?
            .query(&query)?
            .json()?;
        page.next_offset = next_offset(page.carriages.len(), query.offset, query.limit)?;
        Ok(page)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/reports/taxi.rs"]
mod tests;
