use crate::eds::{Eds, Error, TransactionQuery};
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
