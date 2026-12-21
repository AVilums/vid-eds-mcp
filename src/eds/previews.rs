use super::Error;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest::{self, SHA256},
    rand::{SecureRandom, SystemRandom},
};

use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(super) const PREVIEW_TTL: Duration = Duration::from_secs(600);
const CAPACITY: usize = 64;

// Retain no declaration data. A confirmation can be consumed only once,
// even when two HTTP clients race or the first request times out.
#[derive(Default)]
pub(super) struct Previews(Mutex<VecDeque<Review>>);

struct Review {
    id: String,
    created: Instant,
    hash: digest::Digest,
    state: Option<digest::Digest>,
}

impl Previews {
    pub(super) fn issue(&self, body: &str, state: Option<digest::Digest>) -> Result<String, Error> {
        let mut bytes = [0; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| Error::Request)?;
        let id = URL_SAFE_NO_PAD.encode(bytes);
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        if reviews.len() == CAPACITY {
            reviews.pop_front();
        }
        reviews.push_back(Review {
            id: id.clone(),
            created: Instant::now(),
            hash,
            state,
        });
        Ok(id)
    }

    pub(super) fn consume(&self, id: &str, body: &str) -> Result<Option<digest::Digest>, Error> {
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        let index = reviews
            .iter()
            .position(|r| {
                r.id == id && r.hash.as_ref() == hash.as_ref() && r.created.elapsed() < PREVIEW_TTL
            })
            .ok_or(Error::InvalidInput(
                "Preview expired, used or changed. Review a new preview before confirming",
            ))?;
        Ok(reviews.remove(index).and_then(|review| review.state))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/previews.rs"]
mod tests;
