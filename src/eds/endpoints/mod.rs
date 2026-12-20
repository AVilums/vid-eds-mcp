use super::Error;
use serde::{Deserialize, Deserializer};

pub mod documents;
pub mod organization;
pub mod reports;

fn validate_optional_text(
    value: Option<&str>,
    max: usize,
    message: &'static str,
) -> Result<(), Error> {
    if value.is_some_and(|s| s.trim().is_empty() || s.chars().count() > max) {
        return Err(Error::InvalidInput(message));
    }
    Ok(())
}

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
    validate_date_range(
        Some(from),
        until,
        "period_from must be on or before period_until",
    )
}

fn validate_date_range(
    from: Option<&str>,
    until: Option<&str>,
    order_error: &'static str,
) -> Result<(), Error> {
    for date in [from, until].into_iter().flatten() {
        validate_date(date)?;
    }
    if let (Some(from), Some(until)) = (from, until)
        && from > until
    {
        return Err(Error::InvalidInput(order_error));
    }
    Ok(())
}

// Omitted fields and explicit nulls use the same pagination defaults.
fn default_limit() -> i32 {
    10
}

fn deserialize_limit<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    Ok(Option::<i32>::deserialize(d)?.unwrap_or(default_limit()))
}

fn deserialize_offset<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    Ok(Option::<i32>::deserialize(d)?.unwrap_or_default())
}

fn validate_page(offset: i32, limit: i32) -> Result<(), Error> {
    if !(1..=100).contains(&limit) || offset < 0 || offset.checked_add(limit).is_none() {
        return Err(Error::InvalidInput(
            "Use limit 1–100 and a nonnegative offset within the EDS page range",
        ));
    }
    Ok(())
}

// VID doesn't return a total. A full page may be followed by an empty one.
fn next_offset(count: usize, offset: i32, limit: i32) -> Result<Option<i32>, Error> {
    if count > limit as usize {
        return Err(Error::InvalidResponse);
    }
    Ok((count == limit as usize).then(|| offset + limit))
}

#[cfg(test)]
#[path = "../../../tests/unit/endpoints.rs"]
mod tests;
