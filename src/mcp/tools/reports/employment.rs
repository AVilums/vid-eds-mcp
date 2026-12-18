use super::ReportDate;
use crate::{
    eds::{Eds, Error, TaxBookQuery},
    mcp::tools::Empty,
};
use serde::Serialize;

pub(in crate::mcp::tools) fn list_dependents(eds: &Eds, _: Empty) -> Result<impl Serialize, Error> {
    eds.list_dependents()
}

pub(in crate::mcp::tools) fn list_employee_work_periods(
    eds: &Eds,
    input: ReportDate,
) -> Result<impl Serialize, Error> {
    eds.list_employee_work_periods(&input.date)
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::mcp::tools) struct ListTaxBooks {
    /// Start date in YYYY-MM-DD format.
    period_from: String,
    /// Optional end date in YYYY-MM-DD format.
    period_until: Option<String>,
    /// Return only books with changes.
    changes_only: Option<bool>,
    /// Personal code of the tax book submitter.
    #[schemars(length(min = 1, max = 11))]
    submitter_code: Option<String>,
    /// Projected monthly tax-free minimum changes. 0 excludes them, 1 includes them, 2 selects only them.
    #[schemars(range(min = 0, max = 2))]
    minimum_changes: Option<i32>,
    /// VID integer flag for hiding reliefs effective before the reporting period.
    exclude_prior_reliefs: Option<i32>,
}

pub(in crate::mcp::tools) fn list_tax_books(
    eds: &Eds,
    input: ListTaxBooks,
) -> Result<impl Serialize, Error> {
    eds.list_tax_books(TaxBookQuery {
        period_from: input.period_from,
        period_until: input.period_until,
        changes_only: input.changes_only,
        submitter_code: input.submitter_code,
        minimum_changes: input.minimum_changes,
        exclude_prior_reliefs: input.exclude_prior_reliefs,
    })
}
