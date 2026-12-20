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
