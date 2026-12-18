use super::*;

#[test]
fn employment_reports_map_dated_records_without_personal_codes() {
    let dependents: Dependents = serde_json::from_value(serde_json::json!({
        "Apgadajamie":[{"Vards":"Example","PersonasKods":"private","DatumsNo":"2026-01-01"}]
    }))
    .unwrap();
    let result = serde_json::to_value(dependents).unwrap();
    assert_eq!(result["dependents"][0]["valid_from"], "2026-01-01");
    assert!(!result.to_string().contains("private"));

    let employees: EmployeeWorkPeriods = serde_json::from_value(serde_json::json!({
        "Darbinieki":[{"Darbinieks":"Example","PeriodsNo":"2026-01-01","PeriodsLidz":null}]
    }))
    .unwrap();
    let result = serde_json::to_value(employees).unwrap();
    assert_eq!(result["employees"][0]["name"], "Example");
    assert!(result["employees"][0]["period_until"].is_null());

    let books: TaxBooks = serde_json::from_value(serde_json::json!({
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
