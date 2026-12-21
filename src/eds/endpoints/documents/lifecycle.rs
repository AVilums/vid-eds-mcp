use super::{Eds, Error, content_route};
use crate::eds::{
    Route,
    operation::{DELETE, SUBMIT},
    reads,
};
use ring::digest::{self, Digest, SHA256};
use serde_json::{Value, json};
use std::{thread, time::Duration};

const DETAILS: &str = "GET /api/doc/{id}";

impl Eds {
    pub(in crate::eds) fn review_document(
        &self,
        route: Route<'_>,
        id: i32,
    ) -> Result<(Value, Digest), Error> {
        let (op, permission, success) = match route {
            Route::Submit => (SUBMIT, "VarIesniegt", "202"),
            Route::Delete => (DELETE, "VarDzest", "204"),
            _ => return Err(Error::InvalidInput("Unsupported document action")),
        };
        let catalog = self.catalog()?;
        let action = catalog.operations.get(op).ok_or(Error::Swagger)?;
        let schema = reads::schema(op, action)?;
        if !action["responses"][success].is_object()
            || action["parameters"].as_array().is_none_or(|a| a.len() != 1)
        {
            return Err(Error::Swagger);
        }
        crate::swagger::validate(&schema, &json!({"id":id})).map_err(Error::Schema)?;
        let mut details = self.read(DETAILS, json!({"id":id}))?;
        if details[permission] != true {
            return Err(Error::InvalidInput(
                "VID does not mark this document eligible for the requested action",
            ));
        }
        let code = details["DokumentaVersija"]
            .as_str()
            .and_then(content_route)
            .ok_or(Error::InvalidResponse)?;
        let key = format!("GET /api/doc/{code}/{{id}}");
        if Route::parse(&key) != Route::Content || !catalog.operations.contains_key(&key) {
            return Err(Error::Swagger);
        }
        // Compare the entire form including file bytes, without storing it in the preview.
        let form: Value = self
            .authenticated(&format!("doc/{code}/{id}"))?
            .json_with_limit(super::attachments::FORM_LIMIT)?;
        if form.as_object().is_none_or(|o| o.is_empty()) {
            return Err(Error::InvalidResponse);
        }
        let mut hash = digest::Context::new(&SHA256);
        hash.update(details.to_string().as_bytes());
        hash.update(form.to_string().as_bytes());
        for key in ["SanemtasAtbildes", "Papildinformacija"] {
            details
                .as_object_mut()
                .ok_or(Error::InvalidResponse)?
                .remove(key);
        }
        Ok((details, hash.finish()))
    }

    pub(in crate::eds) fn apply_document_action(
        &self,
        route: Route<'_>,
        id: i32,
        before: &Value,
    ) -> Result<Value, Error> {
        if !route.action_enabled(self) {
            return Err(Error::InvalidInput("Document action disabled"));
        }
        let response = match route {
            Route::Submit => self
                .authenticated(&format!("doc/{id}/submit"))?
                .send(64 * 1024),
            Route::Delete => self.document_request(id)?.delete(),
            _ => return Err(Error::InvalidInput("Unsupported document action")),
        };
        match response {
            Ok(r) if route == Route::Delete && r.status == 204 => {
                return Ok(json!({"operation":DELETE,"id":id,"deleted":true}));
            }
            Ok(r) if route == Route::Submit && r.status == 202 => (),
            Err(Error::Status(code @ (400 | 401 | 403 | 404 | 409 | 429))) => {
                return Err(Error::Status(code));
            }
            _ => return Err(Error::LifecycleUnknown),
        }
        // 202 only acknowledges the job. Surface observations without inferring VID acceptance.
        let mut result = json!({"operation":SUBMIT,"id":id,"request_accepted":true,"pending":true});
        for delay in [500, 1000, 1500] {
            thread::sleep(Duration::from_millis(delay));
            match self.read(DETAILS, json!({"id":id})) {
                Ok(after) => {
                    for key in ["StatussId", "Statuss", "Iesniegts"] {
                        result[key] = after[key].clone();
                    }
                    if after["Iesniegts"] != before["Iesniegts"]
                        && after["Iesniegts"]
                            .as_str()
                            .is_some_and(|s| !s.trim().is_empty())
                    {
                        result["pending"] = json!(false);
                        break;
                    }
                }
                Err(e) => {
                    result["follow_up_error"] = json!(e.to_string());
                    break;
                }
            }
        }
        Ok(result)
    }
}
