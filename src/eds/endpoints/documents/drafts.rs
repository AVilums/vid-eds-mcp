use super::{Eds, Error};
use crate::http::Reply;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest::{self, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

// Only the original declaration's input fields. VID computes the output lines.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MnV6 {
    #[serde(rename(serialize = "Gads"))]
    #[schemars(range(min = 1000, max = 9999))]
    year: u16,
    #[serde(rename(serialize = "Ceturksnis"))]
    #[schemars(range(min = 1, max = 4))]
    quarter: u8,
    #[serde(rename(serialize = "Epasts"))]
    email: String,
    #[serde(rename(serialize = "Talrunis"))]
    #[schemars(length(min = 1, max = 20))]
    phone: String,
    #[serde(
        rename(serialize = "Sagatavotajs"),
        skip_serializing_if = "Option::is_none"
    )]
    preparer: Option<String>,
    #[serde(
        rename(serialize = "JurForma"),
        skip_serializing_if = "Option::is_none"
    )]
    legal_form: Option<i32>,
    #[serde(
        rename(serialize = "IenakumiVaiApgrozijums"),
        skip_serializing_if = "Option::is_none"
    )]
    income_or_turnover: Option<String>,
    /// Line R1.1, first month of the quarter.
    #[serde(rename(serialize = "R1_1"))]
    month_1: Number,
    /// Line R1.2, second month of the quarter.
    #[serde(rename(serialize = "R1_2"))]
    month_2: Number,
    /// Line R1.3, third month of the quarter.
    #[serde(rename(serialize = "R1_3"))]
    month_3: Number,
    /// Optional R3 rows.
    #[serde(
        default,
        rename(serialize = "R3"),
        skip_serializing_if = "Vec::is_empty"
    )]
    people: Vec<Person>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Person {
    #[serde(rename(serialize = "Kods"))]
    code: String,
    #[serde(rename(serialize = "VardsUzvards"))]
    name: String,
    #[serde(rename(serialize = "IrIpasnieks"))]
    owner: bool,
    #[serde(rename(serialize = "IenakMen1"))]
    month_1: Number,
    #[serde(rename(serialize = "IenakMen2"))]
    month_2: Number,
    #[serde(rename(serialize = "IenakMen3"))]
    month_3: Number,
}

impl MnV6 {
    fn body(&self) -> Result<String, Error> {
        if !(1000..=9999).contains(&self.year) || !(1..=4).contains(&self.quarter) {
            return Err(Error::InvalidInput(
                "Provide a four-digit year and quarter 1 to 4",
            ));
        }
        let valid = |s: &str| !s.trim().is_empty() && !s.contains(char::is_control);
        if !self
            .email
            .split_once('@')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('@'))
            || self.email.contains(char::is_whitespace)
            || !valid(&self.email)
            || !valid(&self.phone)
            || self.phone.chars().count() > 20
        {
            return Err(Error::InvalidInput(
                "Provide an email address and a phone number of up to 20 characters",
            ));
        }
        if self.preparer.as_deref().is_some_and(|s| !valid(s))
            || self
                .income_or_turnover
                .as_deref()
                .is_some_and(|s| !valid(s))
            || self
                .people
                .iter()
                .any(|p| !valid(&p.code) || !valid(&p.name))
        {
            return Err(Error::InvalidInput(
                "Text fields must be nonblank and contain no control characters",
            ));
        }
        let amounts = [&self.month_1, &self.month_2, &self.month_3]
            .into_iter()
            .chain(
                self.people
                    .iter()
                    .flat_map(|p| [&p.month_1, &p.month_2, &p.month_3]),
            );
        if amounts.into_iter().any(|n| n.as_f64().is_none()) {
            return Err(Error::InvalidInput(
                "Monthly amounts must fit the VID number range",
            ));
        }
        serde_json::to_string(self).map_err(|_| Error::Request)
    }
}

#[derive(Serialize)]
pub struct Preview {
    form: &'static str,
    year: u16,
    quarter: u8,
    people_count: usize,
    preview_id: Option<String>,
}

// Retain no declaration data. A confirmation can be consumed only once,
// even when two HTTP clients race or the first POST times out.
#[derive(Default)]
pub struct Previews(Mutex<VecDeque<Review>>);

struct Review {
    id: String,
    created: Instant,
    hash: digest::Digest,
}

impl Previews {
    fn issue(&self, body: &str) -> Result<String, Error> {
        let mut bytes = [0; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| Error::Request)?;
        let id = URL_SAFE_NO_PAD.encode(bytes);
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        if reviews.len() == 64 {
            reviews.pop_front();
        }
        reviews.push_back(Review {
            id: id.clone(),
            created: Instant::now(),
            hash,
        });
        Ok(id)
    }

    fn consume(&self, id: &str, body: &str) -> Result<(), Error> {
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        let index = reviews
            .iter()
            .position(|r| {
                r.id == id
                    && r.hash.as_ref() == hash.as_ref()
                    && r.created.elapsed() < Duration::from_secs(600)
            })
            .ok_or(Error::InvalidInput(
                "Preview expired, used or changed. Review a new preview before confirming",
            ))?;
        reviews.swap_remove_back(index);
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Draft {
    id: i32,
}

impl Eds {
    pub fn preview_mnv6_draft(&self, form: MnV6) -> Result<Preview, Error> {
        let body = form.body()?;
        Ok(Preview {
            form: "MNv6",
            year: form.year,
            quarter: form.quarter,
            people_count: form.people.len(),
            preview_id: self
                .drafts_enabled()
                .then(|| self.previews.issue(&body))
                .transpose()?,
        })
    }

    pub fn create_mnv6_draft(&self, form: MnV6, preview_id: &str) -> Result<Draft, Error> {
        if !self.drafts_enabled() {
            return Err(Error::InvalidInput("Draft creation is disabled"));
        }
        let body = form.body()?;
        let request = self.authenticated("doc/mnv6")?;
        self.previews.consume(preview_id, &body)?;
        draft_result(request.post_json(&body, 64 * 1024))
    }
}

fn draft_result(result: Result<Reply, Error>) -> Result<Draft, Error> {
    match result {
        Ok(reply) if reply.status == 201 => serde_json::from_slice::<i32>(&reply.body)
            .ok()
            .filter(|id| *id > 0)
            .map(|id| Draft { id })
            .ok_or(Error::DraftUnknown),
        Err(Error::Status(409)) => Err(Error::DraftConflict),
        Err(Error::Status(code @ (400 | 401 | 403 | 429))) => Err(Error::Status(code)),
        _ => Err(Error::DraftUnknown),
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/documents/drafts.rs"]
mod tests;
