use super::{Eds, forms};

pub(super) const VALIDATE: &str = "GET /api/doc/{id}/validate";
pub(super) const SUBMIT: &str = "GET /api/doc/{id}/submit";
pub(super) const DELETE: &str = "DELETE /api/doc/{id}";

pub(super) const POSITIONS: &str = "GET /api/officials/positions";
pub(super) const PAYMENTS: &str = "GET /api/reports/paymenttransactions";
pub(super) const TAXI: &str = "GET /api/reports/taxicarriages";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DraftRoute<'a> {
    pub(super) key: &'a str,
    pub(super) code: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    Read,
    Content(&'a str),
    Draft(DraftRoute<'a>),
    Validate,
    Submit,
    Delete,
    Unsupported,
}

impl<'a> Route<'a> {
    // VID uses GET for actions too. Discovery alone never grants access.
    pub fn parse(key: &'a str) -> Self {
        match key {
            VALIDATE => Self::Validate,
            SUBMIT => Self::Submit,
            DELETE => Self::Delete,
            "GET /api/doc"
            | "GET /api/doc/{id}"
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
            _ => {
                if let Some(code) = key
                    .strip_prefix("POST /api/doc/")
                    .filter(|c| forms::versioned(c))
                {
                    return Self::Draft(DraftRoute { key, code });
                }
                if let Some(code) = key
                    .strip_prefix("GET /api/doc/")
                    .and_then(|path| path.strip_suffix("/{id}"))
                    .filter(|c| forms::versioned(c))
                {
                    return Self::Content(code);
                }
                Self::Unsupported
            }
        }
    }

    pub fn is_read(self) -> bool {
        matches!(self, Self::Read | Self::Content(_))
    }

    pub fn action_enabled(self, eds: &Eds) -> bool {
        match self {
            Self::Validate => eds.settings.validation_enabled,
            Self::Submit => eds.settings.submission_enabled,
            Self::Delete => eds.settings.deletion_enabled,
            Self::Draft(_) => eds.settings.drafts_enabled,
            Self::Read | Self::Content(_) | Self::Unsupported => false,
        }
    }
}
