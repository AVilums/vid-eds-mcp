use super::*;
#[test]
fn only_created_with_positive_integer_id_is_success() {
    let result = |status, body: &str| {
        draft_result(Ok(Reply {
            status,
            retry_after_secs: None,
            body: body.as_bytes().to_vec(),
        }))
    };
    assert_eq!(result(201, "42").unwrap(), 42);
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
    assert!(matches!(
        draft_result(Err(Error::RateLimited(Some(60)))),
        Err(Error::RateLimited(Some(60)))
    ));
    for code in [400, 401, 403] {
        assert!(matches!(draft_result(Err(Error::Status(code))),Err(Error::Status(n)) if n==code));
    }
    assert!(matches!(
        draft_result(Err(Error::Status(409))),
        Err(Error::DraftConflict)
    ));
    for err in [
        Error::Timeout,
        Error::Connection,
        Error::Request,
        Error::TooLarge,
        Error::Status(500),
    ] {
        assert!(matches!(draft_result(Err(err)), Err(Error::DraftUnknown)));
    }
}
