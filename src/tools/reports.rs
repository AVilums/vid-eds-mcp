use super::reply;
use crate::Server;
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
}
