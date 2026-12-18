use super::*;
use crate::config::Settings;

#[test]
fn report_requires_a_calendar_date() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        ..Settings::default()
    });
    for date in ["2025-02-29", "2026-1-01", ""] {
        assert!(matches!(
            eds.budget_payment_request(date),
            Err(Error::InvalidInput(_))
        ));
    }
    let request = eds.budget_payment_request("2024-02-29").unwrap();
    assert_eq!(
        request.path,
        "/api/reports/budgetpaymentstatus?datums=2024-02-29"
    );
}

#[test]
fn report_preserves_signs_precision_and_missing_amounts() {
    let report: BudgetPaymentStatus = serde_json::from_str(
        r#"{
        "ParadsParmaksa":-123456789012345.67,
        "NakotnesMaksajumi":0,
        "Nodokli":[{"Veids":"Example","SummaNeattiecinata":null}],
        "NodokliKopa":{"Pamatsumma":12.34},
        "Saistibas":[{"Dokuments":"001","AprekinataSumma":-3.21,"RaditMuitasPazinojumu":true}]
    }"#,
    )
    .unwrap();
    let result = serde_json::to_value(report).unwrap();
    assert_eq!(result["balance"].to_string(), "-123456789012345.67");
    assert_eq!(result["future_payments"], 0);
    assert!(result["taxes"][0]["unallocated_payments"].is_null());
    assert_eq!(result["tax_totals"]["principal"].to_string(), "12.34");
    assert_eq!(result["obligations"][0]["document_number"], "001");
    assert_eq!(result["obligations"][0]["customs_multiple_due_dates"], true);
    assert_eq!(
        result["obligations"][0]["assessed_amount"].to_string(),
        "-3.21"
    );
    assert!(serde_json::from_str::<BudgetPaymentStatus>("{}").is_err());
}

#[test]
fn transactions_include_optional_information() {
    let page: TransactionPage = serde_json::from_value(serde_json::json!({
        "Transakcijas":[
            {"Datums":"2021-01-01","Summa":1,"Info":"Example"},
            {"Datums":"2021-01-02","Summa":-1}
        ]
    }))
    .unwrap();
    let result = serde_json::to_value(page).unwrap();
    assert_eq!(result["transactions"][0]["additional_info"], "Example");
    assert!(result["transactions"][1]["additional_info"].is_null());
}
