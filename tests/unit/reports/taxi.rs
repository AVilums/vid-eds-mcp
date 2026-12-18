use super::*;

#[test]
fn taxi_preserves_codes_and_amounts_without_driver_identity() {
    let trips: TaxiPage = serde_json::from_str(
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
