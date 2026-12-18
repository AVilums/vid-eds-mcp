pub(super) mod employment;
pub(super) mod payments;
pub(super) mod residency;
pub(super) mod taxi;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ReportDate {
    /// Report date in YYYY-MM-DD format.
    date: String,
}
