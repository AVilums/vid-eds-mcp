use super::*;
use crate::config::Settings;

#[test]
fn disabled_validation_stops_before_authentication() {
    let eds = Eds::new(Settings::default());
    assert!(matches!(
        eds.validate_document(42),
        Err(Error::InvalidInput(_))
    ));
}

#[test]
fn disabled_document_previews_still_require_one_positive_i32() {
    let eds = Eds::new(Default::default());
    for operation in [VALIDATE, DELETE] {
        for input in [
            json!({"id":0}),
            json!({"id":2147483648u64}),
            json!({"id":"1"}),
            json!({"id":1.0}),
            json!({"id":1,"extra":false}),
        ] {
            assert!(matches!(
                eds.preview_action(operation, &input),
                Err(Error::InvalidInput(_))
            ));
        }
        let preview = eds
            .preview_action(operation, &json!({"id":i32::MAX}))
            .unwrap();
        assert_eq!(preview["summary"]["id"], i32::MAX);
        assert!(preview["preview_id"].is_null());
    }
}
