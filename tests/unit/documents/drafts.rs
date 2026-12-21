use super::*;
#[test]
fn review_is_bound_to_body_single_use_and_expires() {
    let reviews = Previews::default();
    let id = reviews.issue("original").unwrap();
    assert!(reviews.consume(&id, "changed").is_err());
    reviews.consume(&id, "original").unwrap();
    assert!(reviews.consume(&id, "original").is_err());
    let id = reviews.issue("original").unwrap();
    reviews.0.lock().unwrap()[0].created -= Duration::from_secs(601);
    assert!(reviews.consume(&id, "original").is_err());
}

#[test]
fn only_created_with_positive_integer_id_is_success() {
    let result = |status, body: &str| {
        draft_result(Ok(Reply {
            status,
            body: body.as_bytes().to_vec(),
        }))
    };
    assert_eq!(result(201, "42").unwrap().id, 42);
    for (status, body) in [
        (200, "42"),
        (202, "42"),
        (201, "0"),
        (201, "-1"),
        (201, "{}"),
        (201, ""),
    ] {
        assert!(matches!(result(status, body), Err(Error::DraftUnknown)));
    }
    for code in [400, 401, 403, 429] {
        assert!(matches!(draft_result(Err(Error::Status(code))),Err(Error::Status(n)) if n==code));
    }
    assert!(matches!(
        draft_result(Err(Error::Status(409))),
        Err(Error::DraftConflict)
    ));
    for err in [Error::Request, Error::TooLarge, Error::Status(500)] {
        assert!(matches!(draft_result(Err(err)), Err(Error::DraftUnknown)));
    }
}
