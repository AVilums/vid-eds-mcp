use super::*;
#[test]
fn review_is_bound_to_body_single_use_and_expires() {
    let reviews = Previews::default();
    let id = reviews.issue(binding("draft", "original"), None).unwrap();
    assert!(reviews.consume(&id, binding("draft", "changed")).is_err());
    assert!(reviews.consume(&id, binding("other", "original")).is_err());
    reviews.consume(&id, binding("draft", "original")).unwrap();
    assert!(reviews.consume(&id, binding("draft", "original")).is_err());
    let id = reviews.issue(binding("draft", "original"), None).unwrap();
    reviews.0.lock().unwrap()[0].created -= PREVIEW_TTL;
    assert!(reviews.consume(&id, binding("draft", "original")).is_err());
}

#[test]
fn consuming_an_approval_preserves_eviction_order() {
    let reviews = Previews::default();
    let issue = || reviews.issue(binding("draft", "body"), None).unwrap();
    let ids: Vec<_> = (0..PREVIEW_CAPACITY).map(|_| issue()).collect();
    reviews.consume(&ids[0], binding("draft", "body")).unwrap();
    issue();
    issue();
    assert!(reviews.consume(&ids[1], binding("draft", "body")).is_err());
    reviews
        .consume(ids.last().unwrap(), binding("draft", "body"))
        .unwrap();
}

#[test]
fn concurrent_confirmations_consume_one_preview_once() {
    let reviews = Previews::default();
    let id = reviews.issue(binding("draft", "body"), None).unwrap();
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let confirm = || {
            start.wait();
            reviews.consume(&id, binding("draft", "body")).is_ok()
        };
        let other = scope.spawn(confirm);
        assert_ne!(confirm(), other.join().unwrap());
    });
}
