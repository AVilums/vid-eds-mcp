use std::path::PathBuf;
#[derive(Default)]
pub struct Settings {
    pub spec_file: Option<PathBuf>,
    pub key: Option<String>,
}
impl Settings {
    pub fn load() -> Self {
        Self {
            spec_file: std::env::var_os("VID_EDS_SPEC_FILE").map(Into::into),
            key: std::env::var("VID_EDS_KEY").ok(),
        }
    }
}
