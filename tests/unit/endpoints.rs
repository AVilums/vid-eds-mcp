use super::*;

#[test]
fn only_full_pages_have_a_next_offset() {
    assert_eq!(next_offset(0, 20, 10).unwrap(), None);
    assert_eq!(next_offset(9, 20, 10).unwrap(), None);
    assert_eq!(next_offset(10, 20, 10).unwrap(), Some(30));
    assert!(matches!(
        next_offset(11, 20, 10),
        Err(Error::InvalidResponse)
    ));
}

#[test]
fn optional_text_rejects_blanks_and_counts_characters() {
    let check = |value| validate_optional_text(value, 2, "invalid filter");
    assert!(check(None).is_ok());
    assert!(check(Some("āč")).is_ok());
    for value in ["", "  ", "āčē"] {
        assert!(matches!(
            check(Some(value)),
            Err(Error::InvalidInput("invalid filter"))
        ));
    }
}

#[test]
fn shared_queries_accept_english_filters_and_encode_vid_parameters() {
    use crate::eds::{DocumentQuery, OfficialQuery, TaxBookQuery, TaxiQuery, TransactionQuery};
    use serde_json::{Value, json};

    fn encode<T: serde::de::DeserializeOwned + serde::Serialize>(args: Value) -> String {
        serde_urlencoded::to_string(serde_json::from_value::<T>(args).unwrap()).unwrap()
    }

    assert_eq!(
        encode::<DocumentQuery>(json!({"status_id":2, "offset":null})),
        "statussId=2&atgrieztIerakstus=10&izlaistIerakstus=0"
    );
    assert!(serde_json::from_value::<DocumentQuery>(json!({"statussId":2})).is_err());

    for args in [
        json!({}),
        json!({"current_only":null, "limit":null, "offset":null}),
    ] {
        assert_eq!(
            encode::<OfficialQuery>(args),
            "aktuals=true&izlaistIerakstus=0&atgrieztIerakstus=10"
        );
    }
    assert_eq!(
        encode::<OfficialQuery>(json!({"current_only":false, "offset":5, "limit":20})),
        "aktuals=false&izlaistIerakstus=5&atgrieztIerakstus=20"
    );
    assert_eq!(
        encode::<TaxBookQuery>(json!({"period_from":"2025-01-01", "changes_only":true})),
        "periodsNo=2025-01-01&tikaiIzmainas=true"
    );
    let period = json!({"period_from":"2025-01-01", "period_until":"2025-01-31"});
    let expected =
        "periodsNo=2025-01-01&periodsLidz=2025-01-31&izlaistIerakstus=0&atgrieztIerakstus=10";
    assert_eq!(encode::<TransactionQuery>(period.clone()), expected);
    assert_eq!(encode::<TaxiQuery>(period), expected);
}
