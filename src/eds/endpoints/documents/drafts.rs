use super::{Eds, Error};
use crate::http::Reply;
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
    pub(crate) fn issue(&self, body: &str) -> Result<String, Error> {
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

    pub(crate) fn consume(&self, id: &str, body: &str) -> Result<(), Error> {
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

pub(crate) struct Draft {
    pub(crate) id: i32,
}

impl Eds {
    pub(in crate::eds) fn create_draft(&self, code: &str, body: &str) -> Result<Draft, Error> {
        if !self.drafts_enabled()
            || crate::eds::forms::draft_code(&format!("POST /api/doc/{code}")).is_none()
        {
            return Err(Error::InvalidInput(
                "Draft creation disabled or unsupported",
            ));
        }
        let request = self.authenticated(&format!("doc/{code}"))?;
        draft_result(request.post_json(body, 64 * 1024))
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
