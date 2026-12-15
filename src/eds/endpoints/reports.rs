use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, fetch_json},
};
use serde::{Deserialize, Serialize};
use serde_json::Number;

#[derive(Deserialize, Serialize)]
pub struct BudgetPaymentStatus {
    #[serde(alias = "ParadsParmaksa")]
    balance: Number,
    #[serde(alias = "NakotnesMaksajumi")]
    future_payments: Option<Number>,
    #[serde(alias = "SummaNeattiecinata")]
    unallocated_payments: Option<Number>,
    #[serde(alias = "Nodokli")]
    taxes: Option<Vec<Tax>>,
    #[serde(alias = "NodokliKopa")]
    tax_totals: Option<Tax>,
    #[serde(alias = "Saistibas")]
    obligations: Option<Vec<Obligation>>,
}

#[derive(Deserialize, Serialize)]
struct Tax {
    #[serde(alias = "Veids")]
    tax_type: Option<String>,
    #[serde(alias = "ParadsParmaksa")]
    balance: Option<Number>,
    #[serde(alias = "Pamatsumma")]
    principal: Option<Number>,
    #[serde(alias = "NokavejumaNauda")]
    late_fees: Option<Number>,
    #[serde(alias = "SodaNauda")]
    penalties: Option<Number>,
    #[serde(alias = "SummaNeattiecinata")]
    unallocated_payments: Option<Number>,
}

#[derive(Deserialize, Serialize)]
struct Obligation {
    #[serde(alias = "Veids")]
    obligation_type: Option<String>,
    #[serde(alias = "Dokuments")]
    document_number: Option<String>,
    #[serde(alias = "PeriodsNo")]
    period_from: Option<String>,
    #[serde(alias = "PeriodsLidz")]
    period_until: Option<String>,
    #[serde(alias = "AprekinataSumma")]
    assessed_amount: Option<Number>,
    #[serde(alias = "ParadsParmaksa")]
    balance: Option<Number>,
    #[serde(alias = "RaditMuitasPazinojumu")]
    customs_multiple_due_dates: Option<bool>,
}

impl Eds {
    fn budget_payment_request(&self, date: &str) -> Result<reqwest::RequestBuilder, Error> {
        super::validate_date(date)?;
        Ok(self
            .authenticated("reports/budgetpaymentstatus")?
            .query(&[("datums", date)]))
    }

    pub async fn get_budget_payment_status(
        &self,
        date: &str,
    ) -> Result<BudgetPaymentStatus, Error> {
        fetch_json(self.budget_payment_request(date)?, DEFAULT_JSON_LIMIT).await
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/reports.rs"]
mod tests;
