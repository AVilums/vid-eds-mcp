use super::*;
use crate::config::Settings;

fn details(status: i32, error: &str) -> DocumentDetails {
    serde_json::from_value(serde_json::json!({
        "Id":42, "DokumentaVeids":"Example", "Izveidots":"2026-01-01",
        "StatussId":status, "Statuss":"Example", "IrBridinajumi":false,
        "ParbaudesRezultats":{"Kluda":[error]}
    }))
    .unwrap()
}

#[test]
fn unchanged_feedback_and_processing_are_pending() {
    let before = details(1, "old");
    assert!(!fresh_result(&before, &before));
    assert!(!fresh_result(&before, &details(9, "new")));
    assert!(fresh_result(&before, &details(1, "new")));
    assert!(fresh_result(&before, &details(0, "")));
}

#[test]
fn disabled_validation_stops_before_authentication() {
    let eds = Eds::new(Settings::default());
    assert!(matches!(
        eds.validate_document(42),
        Err(Error::InvalidInput(_))
    ));
}
