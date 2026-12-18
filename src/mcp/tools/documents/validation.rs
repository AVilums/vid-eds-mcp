use crate::eds::{Eds, Error};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::mcp::tools) struct ValidateDocument {
    /// EDS document ID reviewed by the user.
    #[schemars(range(min = 1))]
    id: i32,
    /// Set true only when the user explicitly requested validation of this ID.
    confirm: bool,
}

pub(in crate::mcp::tools) fn validate_document(
    eds: &Eds,
    input: ValidateDocument,
) -> Result<impl Serialize, Error> {
    if !input.confirm {
        return Err(Error::InvalidInput(
            "Confirm validation for this document before proceeding",
        ));
    }
    eds.validate_document(input.id)
}
