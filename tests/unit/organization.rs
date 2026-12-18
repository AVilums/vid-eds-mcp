use super::*;

#[test]
fn official_filters_keep_start_and_end_dates_separate() {
    let mut query = OfficialQuery {
        name: None,
        position: None,
        personal_code: Some("00123456789".into()),
        started_from: Some("2024-02-29".into()),
        started_until: Some("2024-03-01".into()),
        ended_from: Some("2025-01-01".into()),
        ended_until: Some("2025-01-31".into()),
        civil_servant: Some(false),
        acting: Some(true),
        current_only: false,
        offset: 0,
        limit: 10,
    };
    query.validate().unwrap();
    assert_eq!(
        serde_urlencoded::to_string(&query).unwrap(),
        concat!(
            "personasKods=00123456789&datumsNoIntervalsNo=2024-02-29&datumsNoIntervalsLidz=2024-03-01",
            "&datumsLidzIntervalsNo=2025-01-01&datumsLidzIntervalsLidz=2025-01-31",
            "&ierednis=false&aizvieto=true&aktuals=false&izlaistIerakstus=0&atgrieztIerakstus=10"
        )
    );
    query.ended_until = Some("2024-12-31".into());
    assert!(query.validate().is_err());
}

#[test]
fn official_results_exclude_personal_codes() {
    let official: Official = serde_json::from_value(serde_json::json!({
        "VardsUzvards":"Example", "PersonasKods":"private", "AmataKods":"001",
        "AmataNosaukums":"Example", "DatumsNo":"2024-01-01", "Aizvieto":false
    }))
    .unwrap();
    assert!(
        !serde_json::to_string(&official)
            .unwrap()
            .contains("private")
    );
}
