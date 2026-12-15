mod catalogue;
pub mod documents;
pub mod reports;

fn validate_date(date: &str) -> Result<(), super::Error> {
    if date.len() == 10
        && date
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|parsed| parsed.to_string() == date)
    {
        Ok(())
    } else {
        Err(super::Error::InvalidInput("Use a valid YYYY-MM-DD date"))
    }
}
pub mod organization;
