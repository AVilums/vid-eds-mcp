use super::Error;

mod catalogue;
pub mod documents;
pub mod organization;
pub mod reports;

fn validate_date(date: &str) -> Result<(), Error> {
    if date.len() == 10
        && date
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|parsed| parsed.to_string() == date)
    {
        Ok(())
    } else {
        Err(Error::InvalidInput("Use a valid YYYY-MM-DD date"))
    }
}

fn validate_period(from: &str, until: Option<&str>) -> Result<(), Error> {
    validate_date(from)?;
    if let Some(until) = until {
        validate_date(until)?;
        if from > until {
            return Err(Error::InvalidInput(
                "period_from must be on or before period_until",
            ));
        }
    }
    Ok(())
}

fn validate_page(offset: i32, limit: i32) -> Result<(), Error> {
    if !(1..=100).contains(&limit) || offset < 0 || offset.checked_add(limit).is_none() {
        return Err(Error::InvalidInput(
            "Use limit 1–100 and a nonnegative offset within the EDS page range",
        ));
    }
    Ok(())
}
