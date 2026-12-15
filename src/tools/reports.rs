use super::reply;
use crate::{Server, eds::TransactionQuery};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportDate {
    /// Report date in YYYY-MM-DD format.
    date: String,
}

#[tool_router(router = reports_router, vis = "pub(crate)")]
impl Server {
    #[tool(
        annotations(read_only_hint = true),
        description = "Get VID budget payment status on a given date, including tax totals, obligations, future and unallocated payments. Negative balances mean debt, positive balances mean overpayment. Negative assessed amounts are charges, positive amounts are reductions."
    )]
    async fn get_budget_payment_status(
        &self,
        Parameters(input): Parameters<ReportDate>,
    ) -> CallToolResult {
        #[derive(serde::Serialize)]
        struct DatedReport<T> {
            date: String,
            report: T,
        }

        let date = input.date;
        let result = self.0.get_budget_payment_status(&date).await;
        reply(result.map(|report| DatedReport { date, report }))
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "List VID assessments and payment transactions by transaction date. Optionally filter by obligation document or payment order number. Pass next_offset as offset with the same filters to continue. A full page may be followed by an empty page."
    )]
    async fn list_payment_transactions(
        &self,
        Parameters(input): Parameters<ListPaymentTransactions>,
    ) -> CallToolResult {
        let query = TransactionQuery {
            period_from: input.period_from,
            period_until: input.period_until,
            obligation_document_number: input.obligation_document_number,
            payment_order_number: input.payment_order_number,
            offset: input.offset.unwrap_or(0),
            limit: input.limit.unwrap_or(10),
        };
        reply(self.0.list_payment_transactions(query).await)
    }
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListPaymentTransactions {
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
