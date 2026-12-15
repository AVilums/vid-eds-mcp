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

#[derive(Serialize)]
pub struct TransactionQuery {
    #[serde(rename = "periodsNo")]
    pub period_from: String,
    #[serde(rename = "periodsLidz")]
    pub period_until: String,
    #[serde(rename = "saistibasDokumentaNr")]
    pub obligation_document_number: Option<String>,
    #[serde(rename = "maksajumaUzdevumaNr")]
    pub payment_order_number: Option<String>,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
}

impl TransactionQuery {
    fn validate(&self) -> Result<(), Error> {
        super::validate_date(&self.period_from)?;
        super::validate_date(&self.period_until)?;
        if self.period_from > self.period_until {
            return Err(Error::InvalidInput(
                "period_from must be on or before period_until",
            ));
        }
        if !(1..=100).contains(&self.limit)
            || self.offset < 0
            || self.offset.checked_add(self.limit).is_none()
        {
            return Err(Error::InvalidInput(
                "Use limit 1–100 and a nonnegative offset within the EDS page range",
            ));
        }
        for number in [&self.obligation_document_number, &self.payment_order_number]
            .into_iter()
            .flatten()
        {
            if number.trim().is_empty() || number.chars().count() > 250 {
                return Err(Error::InvalidInput(
                    "Provide 1–250 characters per reference number or omit the filter",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
struct Transaction {
    #[serde(alias = "Datums")]
    date: String,
    #[serde(alias = "Summa")]
    amount: Number,
    #[serde(alias = "SummasVeids")]
    amount_type: Option<String>,
    #[serde(alias = "Aprekins")]
    assessment_or_payment: Option<String>,
    #[serde(alias = "AprekinaPamatojums")]
    assessment_basis: Option<String>,
    #[serde(alias = "SaistibasVeids")]
    obligation_type: Option<String>,
    #[serde(alias = "SaistibasDokumentaNr")]
    obligation_document_number: Option<String>,
    #[serde(alias = "MaksajumaUzdevumaNr")]
    payment_order_number: Option<String>,
    #[serde(alias = "SaistitaDokumentaNr")]
    related_document_number: Option<String>,
    #[serde(alias = "IenemumuVeids")]
    revenue_type: Option<String>,
    #[serde(alias = "BudzetaKlasifikacijasKods")]
    budget_classification_code: Option<String>,
    #[serde(alias = "PeriodsNo")]
    tax_period_from: Option<String>,
    #[serde(alias = "PeriodsLidz")]
    tax_period_until: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct TransactionPage {
    #[serde(alias = "Transakcijas")]
    transactions: Vec<Transaction>,
    #[serde(skip_deserializing)]
    next_offset: Option<i32>,
}

impl Eds {
    pub async fn list_payment_transactions(
        &self,
        query: TransactionQuery,
    ) -> Result<TransactionPage, Error> {
        query.validate()?;
        let request = self
            .authenticated("reports/paymenttransactions")?
            .query(&query);
        let mut page: TransactionPage = fetch_json(request, DEFAULT_JSON_LIMIT).await?;
        if page.transactions.len() > query.limit as usize {
            return Err(Error::InvalidResponse);
        }
        if page.transactions.len() == query.limit as usize {
            page.next_offset = Some(query.offset + query.limit);
        }
        Ok(page)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/reports.rs"]
mod tests;
