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
