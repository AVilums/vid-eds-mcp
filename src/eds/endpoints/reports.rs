use crate::eds::{Eds, Error, client::fetch};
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
        let parsed = date
            .parse::<chrono::NaiveDate>()
            .map_err(|_| Error::InvalidInput("Use a valid YYYY-MM-DD report date"))?;
        if date.len() != 10 || parsed.to_string() != date {
            return Err(Error::InvalidInput("Use a valid YYYY-MM-DD report date"));
        }
        Ok(self
            .authenticated("reports/budgetpaymentstatus")?
            .query(&[("datums", date)]))
    }

    pub async fn budget_payment_status(&self, date: &str) -> Result<BudgetPaymentStatus, Error> {
        let bytes = fetch(self.budget_payment_request(date)?, 2 * 1024 * 1024).await?;
        serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/reports.rs"]
mod tests;
