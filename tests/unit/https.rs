use super::*;

#[test]
fn separates_public_and_authenticated_requests() {
    let client = Client::new("eds.vid.gov.lv");
    let public = client.request("/api/help/docs/default", None).unwrap();
    assert!(!public.contains("authorization:"));
    let private = client.request("/api/doc/states", Some("dummy")).unwrap();
    assert!(private.starts_with("GET /api/doc/states HTTP/1.1\r\nhost: eds.vid.gov.lv\r\n"));
    assert!(private.ends_with("authorization: Bearer dummy\r\n\r\n"));
    assert!(client.request("/api/doc", Some("invalid\nkey")).is_err());
    assert!(client.request("/api/doc\r\n", None).is_err());
}
