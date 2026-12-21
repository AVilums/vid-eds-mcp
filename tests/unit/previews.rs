use super::*;
#[test]
fn review_is_bound_to_body_single_use_and_expires() {
    let reviews = Previews::default();
    let id = reviews.issue("original", None).unwrap();
    assert!(reviews.consume(&id, "changed").is_err());
    reviews.consume(&id, "original").unwrap();
    assert!(reviews.consume(&id, "original").is_err());
    let id = reviews.issue("original", None).unwrap();
    reviews.0.lock().unwrap()[0].created -= Duration::from_secs(601);
    assert!(reviews.consume(&id, "original").is_err());
}
