use super::{Eds, Error};
use crate::http::Reply;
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
