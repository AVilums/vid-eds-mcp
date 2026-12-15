use crate::eds::{Eds, Error, client::fetch};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct DocumentQuery {
    #[serde(rename = "statussId")]
    pub status_id: Option<i32>,
    #[serde(rename = "dokumentaVeidsKods")]
    pub document_type: Option<String>,
    #[serde(rename = "izveidotsNo")]
    pub created_from: Option<String>,
    #[serde(rename = "izveidotsLidz")]
    pub created_until: Option<String>,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
}

impl DocumentQuery {
    fn validate(&self) -> Result<(), Error> {
        if !(1..=100).contains(&self.limit)
            || self.offset < 0
            || self.offset.checked_add(self.limit).is_none()
        {
            return Err(Error::InvalidInput(
                "Use limit 1–100 and a nonnegative offset within the EDS page range",
            ));
        }
        if self
            .document_type
            .as_ref()
            .is_some_and(|s| s.trim().is_empty())
        {
            return Err(Error::InvalidInput(
                "Provide a document type code or omit document_type",
            ));
        }
        for date in [&self.created_from, &self.created_until]
            .into_iter()
            .flatten()
        {
            if date.len() != 10 || date.parse::<chrono::NaiveDate>().is_err() {
                return Err(Error::InvalidInput("Use valid YYYY-MM-DD creation dates"));
            }
        }
        if let (Some(from), Some(until)) = (&self.created_from, &self.created_until)
            && from > until
        {
            return Err(Error::InvalidInput(
                "created_from must be on or before created_until",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
struct Document {
    #[serde(alias = "Id")]
    id: i32,
    #[serde(alias = "DokumentaVeids")]
    document_type: String,
    #[serde(alias = "Izveidots")]
    created_at: String,
    #[serde(alias = "Iesniegts")]
    submitted_at: Option<String>,
    #[serde(alias = "PeriodsNo")]
    period_from: Option<String>,
    #[serde(alias = "PeriodsLidz")]
    period_until: Option<String>,
    #[serde(alias = "StatussId")]
    status_id: i32,
    #[serde(alias = "Statuss")]
    status: String,
    #[serde(alias = "IrBridinajumi")]
    has_warnings: bool,
}

#[derive(Serialize)]
pub struct DocumentPage {
    documents: Vec<Document>,
    next_offset: Option<i32>,
}

impl Eds {
    fn documents_request(&self, query: &DocumentQuery) -> Result<reqwest::RequestBuilder, Error> {
        query.validate()?;
        Ok(self.authenticated("doc")?.query(query))
    }

    pub async fn list_documents(&self, query: DocumentQuery) -> Result<DocumentPage, Error> {
        let bytes = fetch(self.documents_request(&query)?, 2 * 1024 * 1024).await?;
        decode_page(&bytes, &query)
    }
}

fn decode_page(bytes: &[u8], query: &DocumentQuery) -> Result<DocumentPage, Error> {
    let documents: Vec<Document> =
        serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if documents.len() > query.limit as usize {
        return Err(Error::InvalidResponse);
    }
    let next_offset = (documents.len() == query.limit as usize).then(|| query.offset + query.limit);
    Ok(DocumentPage {
        documents,
        next_offset,
    })
}

#[derive(Deserialize, Serialize)]
pub struct DocumentState {
    #[serde(alias = "Key", alias = "key")]
    pub id: i32,
    #[serde(alias = "Value", alias = "value")]
    pub name: String,
}

impl Eds {
    fn states_request(&self) -> Result<reqwest::RequestBuilder, Error> {
        self.authenticated("doc/states")
    }

    pub async fn document_states(&self) -> Result<Vec<DocumentState>, Error> {
        let bytes = fetch(self.states_request()?, 64 * 1024).await?;
        decode(&bytes)
    }
}

fn decode(bytes: &[u8]) -> Result<Vec<DocumentState>, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    #[test]
    fn states_contract() {
        let eds = Eds::new(Settings {
            key: Some("dummy".into()),
            spec_file: None,
        })
        .unwrap();
        let request = eds.states_request().unwrap().build().unwrap();
        assert_eq!(request.method(), "GET");
        assert_eq!(
            request.url().as_str(),
            "https://eds.vid.gov.lv/api/doc/states"
        );
        assert_eq!(request.headers()["authorization"], "Bearer dummy");
        assert!(request.headers()["authorization"].is_sensitive());
        let states =
            decode(r#"[{"Key":1,"Value":"Kļūdains"},{"Key":5,"Value":"Iesniegts"}]"#.as_bytes())
                .unwrap();
        assert_eq!(states[0].name, "Kļūdains");
        assert_eq!(states[1].id, 5);
        assert_eq!(states[1].name, "Iesniegts");
        assert!(decode(b"[{}]").is_err());
    }

    fn query() -> DocumentQuery {
        DocumentQuery {
            limit: 1,
            offset: 0,
            created_from: None,
            created_until: None,
            document_type: None,
            status_id: None,
        }
    }

    #[test]
    fn documents_request_encodes_filters() {
        let eds = Eds::new(Settings {
            key: Some("dummy".into()),
            spec_file: None,
        })
        .unwrap();
        let request = eds
            .documents_request(&DocumentQuery {
                limit: 10,
                offset: 20,
                status_id: Some(0),
                document_type: Some("A&B".into()),
                created_from: Some("2024-02-29".into()),
                created_until: None,
            })
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.method(), "GET");
        assert_eq!(
            request.url().as_str(),
            "https://eds.vid.gov.lv/api/doc?statussId=0&dokumentaVeidsKods=A%26B&izveidotsNo=2024-02-29&atgrieztIerakstus=10&izlaistIerakstus=20"
        );
    }

    #[test]
    fn rejects_invalid_filters() {
        for input in [
            DocumentQuery {
                limit: 0,
                ..query()
            },
            DocumentQuery {
                limit: 101,
                ..query()
            },
            DocumentQuery {
                offset: -1,
                ..query()
            },
            DocumentQuery {
                offset: i32::MAX,
                ..query()
            },
            DocumentQuery {
                created_from: Some("2025-02-29".into()),
                ..query()
            },
            DocumentQuery {
                created_from: Some("2025-02-01".into()),
                created_until: Some("2025-01-31".into()),
                ..query()
            },
        ] {
            assert!(input.validate().is_err())
        }
    }

    #[test]
    fn page_exposes_only_metadata() {
        let bytes=br#"[{"Id":42,"DokumentaVeids":"Example","Izveidots":"2025-01-01","StatussId":2,"Statuss":"Accepted","IrBridinajumi":false,"Papildinformacija":"private","Iesniegts":null}]"#;
        let page = decode_page(
            bytes,
            &DocumentQuery {
                offset: 3,
                ..query()
            },
        )
        .unwrap();
        assert_eq!(page.next_offset, Some(4));
        assert_eq!(page.documents[0].id, 42);
        assert!(!serde_json::to_string(&page).unwrap().contains("private"));
        assert_eq!(decode_page(b"[]", &query()).unwrap().next_offset, None);
        assert_eq!(
            decode_page(
                bytes,
                &DocumentQuery {
                    limit: 10,
                    ..query()
                }
            )
            .unwrap()
            .next_offset,
            None
        );
        assert!(decode_page(b"[{}]", &query()).is_err());
    }
}
