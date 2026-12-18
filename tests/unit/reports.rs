use super::*;
use crate::config::Settings;

#[test]
fn report_requires_a_calendar_date() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        spec_file: None,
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
    assert_eq!(
        result["obligations"][0]["assessed_amount"].to_string(),
        "-3.21"
    );
    assert!(serde_json::from_str::<BudgetPaymentStatus>("{}").is_err());
}

#[test]
fn employment_reports_map_dated_records_without_personal_codes() {
    let dependents: employment::Dependents = serde_json::from_value(serde_json::json!({
        "Apgadajamie":[{"Vards":"Example","PersonasKods":"private","DatumsNo":"2026-01-01"}]
    }))
    .unwrap();
    let result = serde_json::to_value(dependents).unwrap();
    assert_eq!(result["dependents"][0]["valid_from"], "2026-01-01");
    assert!(!result.to_string().contains("private"));

    let employees: employment::EmployeeWorkPeriods = serde_json::from_value(serde_json::json!({
        "Darbinieki":[{"Darbinieks":"Example","PeriodsNo":"2026-01-01","PeriodsLidz":null}]
    }))
    .unwrap();
    let result = serde_json::to_value(employees).unwrap();
    assert_eq!(result["employees"][0]["name"], "Example");
    assert!(result["employees"][0]["period_until"].is_null());

    let books: employment::TaxBooks = serde_json::from_value(serde_json::json!({
        "Gramatinas":[{
            "Numurs":"001","VardsUzvards":"Example","PersonasKods":"private",
            "IzdosanasDatums":"2025-01-01","DatumsNo":"2026-01-01","IzmainuDatums":"2026-02-01",
            "PrognozetaisMinimums":[{"Veids":"Example","DatumsNo":"2026-01-01",
                "IerakstaDatums":"2026-02-01","Summa":45.67}]
        }]
    }))
    .unwrap();
    let result = serde_json::to_value(books).unwrap();
    assert_eq!(
        result["tax_books"][0]["projected_minimum"][0]["amount"].to_string(),
        "45.67"
    );
    assert!(!result.to_string().contains("private"));
}

#[test]
fn residency_and_taxi_reports_preserve_codes_and_amounts() {
    let certificates: ResidencyCertificates = serde_json::from_value(serde_json::json!({
        "RezidentaApliecibas":[{"RezidencesValsts":"LV","IenakumuVeids":"Example"}]
    }))
    .unwrap();
    assert_eq!(certificates.certificates[0].country.as_deref(), Some("LV"));

    let trips: taxi::TaxiPage = serde_json::from_str(
        r#"{
        "Parvadajumi":[{"ParvadatajaRegNr":"001","AutovaditajaPersonasKods":"private",
        "BrauksanasMaksa":12.30,"Attalums":5.1,"Komisija":0}]
    }"#,
    )
    .unwrap();
    let result = serde_json::to_value(trips).unwrap();
    assert_eq!(result["carriages"][0]["carrier_number"], "001");
    assert_eq!(result["carriages"][0]["fare"].to_string(), "12.30");
    assert!(!result.to_string().contains("private"));
}
