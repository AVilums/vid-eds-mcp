use crate::eds::{
    Eds, Error,
    client::EdsRequest,
    endpoints::{
        default_limit, deserialize_limit, deserialize_offset, next_offset, validate_date,
        validate_optional_text, validate_page, validate_period,
    },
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
    fn budget_payment_request(&self, date: &str) -> Result<EdsRequest<'_>, Error> {
        validate_date(date)?;
        self.authenticated("reports/budgetpaymentstatus")?
            .query(&[("datums", date)])
    }

    pub fn get_budget_payment_status(&self, date: &str) -> Result<BudgetPaymentStatus, Error> {
        self.budget_payment_request(date)?.json()
    }
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ListPaymentTransactions")]
pub struct TransactionQuery {
    /// Start date in YYYY-MM-DD format, earliest 2021-01-01.
    #[serde(rename(serialize = "periodsNo"))]
    period_from: String,
    /// End date in YYYY-MM-DD format.
    #[serde(rename(serialize = "periodsLidz"))]
    period_until: String,
    /// Document number from a budget payment status obligation.
    #[schemars(length(min = 1, max = 250))]
    #[serde(rename(serialize = "saistibasDokumentaNr"))]
    obligation_document_number: Option<String>,
    #[schemars(length(min = 1, max = 250))]
    #[serde(rename(serialize = "maksajumaUzdevumaNr"))]
    payment_order_number: Option<String>,
    /// Zero-based number of records to skip.
    #[schemars(!default, with = "Option<i32>", range(min = 0))]
    #[serde(rename(serialize = "izlaistIerakstus"))]
    #[serde(default, deserialize_with = "deserialize_offset")]
    offset: i32,
    /// Page size, defaults to 10.
    #[schemars(!default, with = "Option<i32>", range(min = 1, max = 100))]
    #[serde(rename(serialize = "atgrieztIerakstus"))]
    #[serde(default = "default_limit", deserialize_with = "deserialize_limit")]
    limit: i32,
}

impl TransactionQuery {
    fn validate(&self) -> Result<(), Error> {
        validate_period(&self.period_from, Some(&self.period_until))?;
        if self.period_from.as_str() < "2021-01-01" {
            return Err(Error::InvalidInput(
                "Payment transactions are available from 2021-01-01",
            ));
        }
        validate_page(self.offset, self.limit)?;
        for number in [&self.obligation_document_number, &self.payment_order_number] {
            validate_optional_text(
                number.as_deref(),
                250,
                "Provide 1–250 characters per reference number or omit the filter",
            )?;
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
    #[serde(alias = "Info")]
    additional_info: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct TransactionPage {
    #[serde(alias = "Transakcijas")]
    transactions: Vec<Transaction>,
    #[serde(skip_deserializing)]
    next_offset: Option<i32>,
}

impl Eds {
    pub fn list_payment_transactions(
        &self,
        query: TransactionQuery,
    ) -> Result<TransactionPage, Error> {
        query.validate()?;
        let mut page: TransactionPage = self
            .authenticated("reports/paymenttransactions")?
            .query(&query)?
            .json()?;
        page.next_offset = next_offset(page.transactions.len(), query.offset, query.limit)?;
        Ok(page)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/reports/payments.rs"]
mod tests;
