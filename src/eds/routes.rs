//! Classify VID operations and enforce the action switches.
use super::Eds;

pub(super) const VALIDATE: &str = "GET /api/doc/{id}/validate";
pub(super) const DOCUMENTS: &str = "GET /api/doc";
pub(super) const DETAILS: &str = "GET /api/doc/{id}";
pub(super) const DELETE: &str = "DELETE /api/doc/{id}";

pub(super) const POSITIONS: &str = "GET /api/officials/positions";
pub(super) const PAYMENTS: &str = "GET /api/reports/paymenttransactions";
pub(super) const TAXI: &str = "GET /api/reports/taxicarriages";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    Read,
    Content(&'a str),
    Draft(&'a str),
    Validate,
    Delete,
    Unsupported,
}

impl<'a> Route<'a> {
    // VID uses GET for actions too. Discovery alone never grants access.
    pub fn parse(key: &'a str) -> Self {
        match key {
            VALIDATE => Self::Validate,
            DELETE => Self::Delete,
            DOCUMENTS
            | DETAILS
            | "GET /api/doc/states"
            | "GET /api/departments"
            | "GET /api/officials"
            | POSITIONS
            | PAYMENTS
            | TAXI
            | "GET /api/reports/budgetpaymentstatus"
            | "GET /api/reports/certificatesofresidency"
            | "GET /api/reports/dependents"
            | "GET /api/reports/employeeworkperiods"
            | "GET /api/reports/taxbooks" => Self::Read,
            _ => match key.split_once(" /api/doc/") {
                Some(("POST", code)) if versioned(code) => Self::Draft(code),
                Some(("GET", path)) => path
                    .strip_suffix("/{id}")
                    .filter(|code| versioned(code))
                    .map_or(Self::Unsupported, Self::Content),
                _ => Self::Unsupported,
            },
        }
    }

    pub fn is_read(self) -> bool {
        matches!(self, Self::Read | Self::Content(_))
    }

    pub fn action_enabled(self, eds: &Eds) -> bool {
        match self {
            Self::Validate => eds.settings.validation_enabled,
            Self::Delete => eds.settings.deletion_enabled,
            Self::Draft(_) => eds.settings.drafts_enabled,
            Self::Read | Self::Content(_) | Self::Unsupported => false,
        }
    }
}

pub(super) fn versioned(code: &str) -> bool {
    static CODE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\A[a-z][a-z0-9]*v[1-9][0-9]*\z").expect("valid VID form pattern")
    });
    CODE.is_match(code)
}
