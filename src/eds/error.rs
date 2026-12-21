#[derive(Debug)]
pub enum Error {
    InvalidInput(&'static str),
    DraftUnknown,
    DraftConflict,
    ValidationUnknown,
    MissingKey,
    Request,
    Status(u16),
    InvalidResponse,
    TooLarge,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(message) => f.write_str(message),
            Self::DraftUnknown => f.write_str("Draft creation outcome unknown. Check list_documents before creating another draft. Do not retry automatically"),
            Self::DraftConflict => f.write_str("EDS returned HTTP 409. Check list_documents for an existing document for this period. Do not retry automatically"),
            Self::ValidationUnknown => f.write_str(
                "Validation outcome unknown. Check get_document before requesting validation again",
            ),
            Self::MissingKey => f.write_str("Configure VID_EDS_KEY with a valid EDS bearer token"),
            Self::Request => f.write_str("EDS request failed"),
            Self::Status(code) => write!(f, "EDS returned HTTP {code}"),
            Self::InvalidResponse => f.write_str("Unexpected EDS response format"),
            Self::TooLarge => f.write_str("EDS response exceeded the size limit"),
        }
    }
}
impl std::error::Error for Error {}
