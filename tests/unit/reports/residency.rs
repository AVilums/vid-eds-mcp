use super::*;

#[test]
fn residency_preserves_country_codes() {
    let certificates: ResidencyCertificates = serde_json::from_value(serde_json::json!({
        "RezidentaApliecibas":[{"RezidencesValsts":"LV","IenakumuVeids":"Example"}]
    }))
    .unwrap();
    assert_eq!(certificates.certificates[0].country.as_deref(), Some("LV"));
}
