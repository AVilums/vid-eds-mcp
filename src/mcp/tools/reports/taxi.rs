use crate::eds::{Eds, Error, TaxiQuery};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::mcp::tools) struct ListTaxiCarriages {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// End date in YYYY-MM-DD format.
    period_until: String,
    /// Select data received on behalf of the configured taxpayer.
    own_records: Option<bool>,
    #[schemars(length(min = 1, max = 11))]
    carrier_number: Option<String>,
    /// Driver personal code or VID registration code.
    #[schemars(length(min = 1, max = 25))]
    driver_code: Option<String>,
    /// Vehicle registration plate.
    #[schemars(length(min = 1, max = 12))]
    vehicle_number: Option<String>,
    /// Zero-based offset. Use next_offset to continue.
    #[schemars(range(min = 0))]
    offset: Option<i32>,
    /// Defaults to 10.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
}

pub(in crate::mcp::tools) fn list_taxi_carriages(
    eds: &Eds,
    input: ListTaxiCarriages,
) -> Result<impl Serialize, Error> {
    eds.list_taxi_carriages(TaxiQuery {
        period_from: input.period_from,
        period_until: input.period_until,
        own_records: input.own_records,
        carrier_number: input.carrier_number,
        driver_code: input.driver_code,
        vehicle_number: input.vehicle_number,
        offset: input.offset.unwrap_or(0),
        limit: input.limit.unwrap_or(10),
    })
}
