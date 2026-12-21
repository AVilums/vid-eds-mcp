use super::*;
#[test]
fn review_is_bound_to_body_single_use_and_expires() {
    let reviews = Previews::default();
    let id = reviews.issue("original", None).unwrap();
    assert!(reviews.consume(&id, "changed").is_err());
    reviews.consume(&id, "original").unwrap();
    assert!(reviews.consume(&id, "original").is_err());
    let id = reviews.issue("original", None).unwrap();
    reviews.0.lock().unwrap()[0].created -= PREVIEW_TTL;
    assert!(reviews.consume(&id, "original").is_err());
}

#[test]
fn consuming_an_approval_preserves_eviction_order() {
    let reviews = Previews::default();
    let issue = || reviews.issue("body", None).unwrap();
    let ids: Vec<_> = (0..PREVIEW_CAPACITY).map(|_| issue()).collect();
    reviews.consume(&ids[0], "body").unwrap();
    issue();
    issue();
    assert!(reviews.consume(&ids[1], "body").is_err());
    reviews.consume(ids.last().unwrap(), "body").unwrap();
}
