use crate::{
    config::Settings,
    eds::{DocumentQuery, Eds, Error, OfficialQuery, TaxBookQuery, TaxiQuery, TransactionQuery},
    mcp::{self, Access, Registry, Tool},
};
use serde::Deserialize;
use serde_json::Value;

mod handlers;
mod inputs;

// One declaration binds the advertised name and schema to the typed handler.
macro_rules! tool {
    ($access:expr, $arg:ident: $input:ty, $module:ident::$handler:ident($($args:expr),*), $description:literal) => {
        tool!($access, $arg: $input, $module::$handler($($args),*), $description, json_result)
    };
    ($access:expr, $arg:ident: $input:ty, $module:ident::$handler:ident($($args:expr),*), $description:literal, $result:path) => {
        Tool {
            access: $access,
            name: stringify!($handler),
            description: $description,
            schema: || schemars::schema_for!($input),
            run: |eds, args| {
                let $arg = <$input>::deserialize(args)
                    .map_err(|_| "Arguments do not match the tool schema")?;
                $module::$handler(eds $(, $args)*)
                    .and_then($result)
                    .map_err(|error| error.to_string())
            },
        }
    };
}

pub fn registry(settings: Settings) -> Registry<Eds> {
    Registry::new(Eds::new(settings), TOOLS)
}

const TOOLS: &[Tool<Eds>] = &[
    tool!(
        Access::ReadOnly,
        input: DocumentQuery,
        Eds::list_documents(input),
        "List EDS document metadata by ID, type, status, creation date, submission date or tax period. Includes submission and deletion permissions, archive status and whether VID has replied. Use next_offset with the same filters to request another page. A full final page may be followed by an empty page."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::GetDocument,
        Eds::get_document(input.id),
        "Get metadata, permissions, validation messages and VID replies for one EDS document by ID. Excludes declaration contents and attachments."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::GetDocument,
        Eds::get_document_content(input.id),
        "Read declaration fields in their original VID format by document ID. Automatically resolves the form version. Excludes attachment bytes. Some versions only support get_document metadata."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::GetDocument,
        Eds::list_document_attachments(input.id),
        "List attachment IDs, filenames, hashes and sizes from one EDS document. Only files marked available can be retrieved. Excludes file bytes."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::GetAttachment,
        Eds::get_document_attachment(input.id, &input.attachment_id),
        "Retrieve one available attachment as an embedded binary resource using its document ID and attachment ID. Maximum file size 4 MiB.",
        handlers::resource_result
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::Empty,
        handlers::list_document_states(input),
        "List EDS document status codes and their Latvian labels. Returns reference data only."
    ),
    tool!(
        Access::ReadOnly,
        _empty: inputs::Empty,
        Eds::list_departments(),
        "List registered EDS structural units (struktūrvienības) including registration numbers, types and addresses."
    ),
    tool!(
        Access::ReadOnly,
        input: OfficialQuery,
        Eds::list_officials(input),
        "List EDS officials (amatpersonas) by appointment dates, position, civil servant or acting status. Set current_only to false for past appointments. Results exclude personal identity codes. Requires permission to view officials."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::ReportDate,
        handlers::get_budget_payment_status(input),
        "Get VID budget payment status on a given date, including tax totals, obligations, future and unallocated payments. Negative balances mean debt, positive balances mean overpayment. Negative assessed amounts are charges, positive amounts are reductions."
    ),
    tool!(
        Access::ReadOnly,
        input: TransactionQuery,
        Eds::list_payment_transactions(input),
        "List VID assessments and payment transactions by transaction date from 2021-01-01 onward. Optionally filter by obligation document or payment order number. Pass next_offset as offset with the same filters to continue. A full page may be followed by an empty page."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::ListPositions,
        handlers::list_official_positions(input),
        "Search the Latvian official position dictionary (amatu klasifikators) by code or title. Use the title as the position filter in list_officials."
    ),
    tool!(
        Access::ReadOnly,
        _empty: inputs::Empty,
        Eds::list_dependents(),
        "List registered dependents (apgādājamie) and their effective dates."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::ReportDate,
        Eds::list_employee_work_periods(&input.date),
        "List employee work periods for the configured employer as of a given date."
    ),
    tool!(
        Access::ReadOnly,
        input: inputs::Period,
        Eds::list_residency_certificates(&input.period_from, &input.period_until),
        "List approved tax residency certificates for the selected period, including country, income type and validity dates."
    ),
    tool!(
        Access::ReadOnly,
        input: TaxBookQuery,
        Eds::list_tax_books(input),
        "List payroll tax books (algas nodokļa grāmatiņas) submitted to the taxpayer. Includes dependents, pension, relief, income tax rate and projected minimum records."
    ),
    tool!(
        Access::ReadOnly,
        input: TaxiQuery,
        Eds::list_taxi_carriages(input),
        "List reported taxi trips for a period with fares, commissions and meter readings. Use next_offset with the same filters to continue."
    ),
    tool!(
        Access::ReadOnly,
        input: crate::eds::MnV6,
        Eds::preview_mnv6_draft(input),
        "Check original MNv6 microenterprise tax declaration inputs locally. Returns a redacted summary and, when creation is enabled, a single-use preview ID valid for 10 minutes. No VID call or tax calculation."
    ),
    tool!(
        Access::Action(Eds::drafts_enabled),
        input: inputs::CreateMnV6Draft,
        handlers::create_mnv6_draft(input),
        "Create an original MNv6 draft for the configured taxpayer after explicit approval of the preview and amounts. Never submits. Do not retry automatically. Check list_documents if uncertain."
    ),
    tool!(
        Access::Action(Eds::validation_enabled),
        input: inputs::ValidateDocument,
        handlers::validate_document(input),
        "Start EDS validation only after explicit user confirmation for this document. Never submits. Use get_document for existing results or pending checks. Do not retry automatically."
    ),
];

fn json_result(output: impl serde::Serialize) -> Result<Value, Error> {
    serde_json::to_value(output)
        .map(mcp::json_result)
        .map_err(|_| Error::InvalidResponse)
}
