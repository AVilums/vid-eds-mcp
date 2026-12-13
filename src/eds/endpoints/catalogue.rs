use crate::eds::{Eds, Error};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Spec {
    paths: BTreeMap<String, Path>,
}
#[derive(Deserialize)]
struct Path {
    get: Option<Operation>,
}
#[derive(Deserialize)]
struct Operation {
    summary: Option<String>,
}
#[derive(Serialize)]
pub struct Entry {
    path: String,
    summary: Option<String>,
}
#[derive(Serialize)]
pub struct Page {
    entries: Vec<Entry>,
    total: usize,
}

impl Eds {
    pub async fn list_get_operations(&self, query: &str, offset: usize) -> Result<Page, Error> {
        let spec: Spec = serde_json::from_slice(&self.specification().await?)
            .map_err(|_| Error::InvalidResponse)?;
        let query = query.to_lowercase();
        let mut entries = Vec::new();
        let mut total = 0;
        for (path, item) in spec.paths {
            let Some(Operation { summary }) = item.get else {
                continue;
            };
            if !path.to_lowercase().contains(&query)
                && !summary
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            if total >= offset && entries.len() < 25 {
                entries.push(Entry { path, summary })
            }
            total += 1;
        }
        Ok(Page { entries, total })
    }
}
