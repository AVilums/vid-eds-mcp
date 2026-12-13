use crate::eds::{Eds, Error, client::fetch};
use serde::{Deserialize, Serialize};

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
}
