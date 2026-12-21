use super::*;
use crate::config::Settings;
use serde_json::{Value, json};

fn form() -> Value {
    json!({"year":2026,"quarter":2,"email":"sample@example.invalid","phone":"dummy",
        "month_1":1,"month_2":2,"month_3":3})
}

#[test]
fn original_mnv6_wire_fields_and_redaction() {
    let mut input = form();
    input["month_2"] = serde_json::from_str("123456789.123456789").unwrap();
    input["people"] = json!([{"code":"synthetic","name":"Example","owner":true,
        "month_1":4,"month_2":5,"month_3":6}]);
    let draft: MnV6 = serde_json::from_value(input).unwrap();
    let body = draft.body().unwrap();
    assert!(body.contains(r#""R1_2":123456789.123456789"#));
    let wire: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        wire["R3"][0],
        json!({"Kods":"synthetic","VardsUzvards":"Example","IrIpasnieks":true,
        "IenakMen1":4,"IenakMen2":5,"IenakMen3":6})
    );
    assert_eq!(wire["Epasts"], "sample@example.invalid");
    assert_eq!(wire["Talrunis"], "dummy");
    assert_eq!(wire["Gads"], 2026);
    assert_eq!(wire["Ceturksnis"], 2);
    assert_eq!(wire.as_object().unwrap().len(), 8);
    let eds = Eds::new(Settings::default());
    let preview = eds.preview_mnv6_draft(draft).unwrap();
    assert_eq!(
        serde_json::to_value(preview).unwrap(),
        json!({
            "form":"MNv6","year":2026,"quarter":2,"people_count":1,"preview_id":null
        })
    );
    assert!(matches!(
        eds.create_mnv6_draft(serde_json::from_value(form()).unwrap(), "fake"),
        Err(Error::InvalidInput(_))
    ));
}

#[test]
fn reject_invalid_period_contacts_and_unsupported_fields() {
    for (field, value) in [
        ("quarter", json!(5)),
        ("year", json!(999)),
        ("phone", json!("123456789012345678901")),
        ("email", json!("invalid")),
        ("preparer", json!(" ")),
        ("NmrKods", json!("dummy")),
        ("month_1", json!("1")),
        ("people", json!([{"code":"dummy"}])),
    ] {
        let mut input = form();
        input[field] = value;
        if let Ok(draft) = serde_json::from_value::<MnV6>(input) {
            assert!(draft.body().is_err(), "{field}");
        }
    }
}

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
