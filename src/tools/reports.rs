use crate::eds::{Eds, Error, TaxBookQuery, TaxiQuery, TransactionQuery};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ReportDate {
    /// Report date in YYYY-MM-DD format.
    date: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListPaymentTransactions {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// End date in YYYY-MM-DD format.
    period_until: String,
    /// Document number from a budget payment status obligation.
    #[schemars(length(min = 1, max = 250))]
    obligation_document_number: Option<String>,
    #[schemars(length(min = 1, max = 250))]
    payment_order_number: Option<String>,
    /// Zero-based number of records to skip.
    #[schemars(range(min = 0))]
    offset: Option<i32>,
    /// Page size, defaults to 10.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
}

pub(super) fn get_budget_payment_status(
    eds: &Eds,
    input: ReportDate,
) -> Result<impl Serialize, Error> {
    #[derive(serde::Serialize)]
    struct DatedReport<T> {
        date: String,
        report: T,
    }

    let date = input.date;
    let result = eds.get_budget_payment_status(&date);
    result.map(|report| DatedReport { date, report })
}

pub(super) fn list_payment_transactions(
    eds: &Eds,
    input: ListPaymentTransactions,
) -> Result<impl Serialize, Error> {
    let query = TransactionQuery {
        period_from: input.period_from,
        period_until: input.period_until,
        obligation_document_number: input.obligation_document_number,
        payment_order_number: input.payment_order_number,
        offset: input.offset.unwrap_or(0),
        limit: input.limit.unwrap_or(10),
    };
    eds.list_payment_transactions(query)
}

pub(super) fn list_dependents(eds: &Eds, _: super::Empty) -> Result<impl Serialize, Error> {
    eds.list_dependents()
}

pub(super) fn list_employee_work_periods(
    eds: &Eds,
    input: ReportDate,
) -> Result<impl Serialize, Error> {
    eds.list_employee_work_periods(&input.date)
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Period {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// End date in YYYY-MM-DD format.
    period_until: String,
}

pub(super) fn list_residency_certificates(
    eds: &Eds,
    input: Period,
) -> Result<impl Serialize, Error> {
    eds.list_residency_certificates(&input.period_from, &input.period_until)
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListTaxBooks {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// Optional end date in YYYY-MM-DD format.
    period_until: Option<String>,
    /// Return only books with changes.
    changes_only: Option<bool>,
    /// Personal code of the tax book submitter.
    #[schemars(length(min = 1, max = 11))]
    submitter_code: Option<String>,
    /// Projected monthly tax-free minimum changes. 0 excludes them, 1 includes them, 2 selects only them.
    #[schemars(range(min = 0, max = 2))]
    minimum_changes: Option<i32>,
    /// VID integer flag for hiding reliefs effective before the reporting period.
    exclude_prior_reliefs: Option<i32>,
}

pub(super) fn list_tax_books(eds: &Eds, input: ListTaxBooks) -> Result<impl Serialize, Error> {
    eds.list_tax_books(TaxBookQuery {
        period_from: input.period_from,
        period_until: input.period_until,
        changes_only: input.changes_only,
        submitter_code: input.submitter_code,
        minimum_changes: input.minimum_changes,
        exclude_prior_reliefs: input.exclude_prior_reliefs,
    })
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListTaxiCarriages {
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

pub(super) fn list_taxi_carriages(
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
