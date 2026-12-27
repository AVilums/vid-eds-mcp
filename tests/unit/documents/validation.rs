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
