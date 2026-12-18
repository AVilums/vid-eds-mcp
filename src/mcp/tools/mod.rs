use crate::eds::{Eds, Error};
use serde_json::{Value, json};

mod documents;
mod organization;
mod reports;

use documents::{attachments, validation};
use reports::{employment, payments, residency, taxi};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Empty {}

struct Tool {
    name: &'static str,
    description: &'static str,
    schema: fn() -> schemars::Schema,
    run: fn(&Eds, Value) -> Result<Value, Error>,
}

// One declaration binds the advertised name and schema to the typed handler.
macro_rules! tool {
    ($module:ident::$handler:ident, $input:ty, $description:literal) => {
        tool!($module::$handler, $input, $description, json_result)
    };
    ($module:ident::$handler:ident, $input:ty, $description:literal, $result:path) => {
        Tool {
            name: stringify!($handler),
            description: $description,
            schema: || schemars::schema_for!($input),
            run: |eds, args| {
                let input: $input = serde_json::from_value(args)
                    .map_err(|_| Error::InvalidInput("Arguments do not match the tool schema"))?;
                let output = $module::$handler(eds, input)?;
                $result(output)
            },
        }
    };
}

const READ_TOOLS: &[Tool] = &[
    tool!(
        documents::list_documents,
        documents::ListDocuments,
        "List EDS document metadata by ID, type, status, creation date, submission date or tax period. Includes submission and deletion permissions, archive status and whether VID has replied. Use next_offset with the same filters to request another page. A full final page may be followed by an empty page."
    ),
    tool!(
        documents::get_document,
        documents::GetDocument,
        "Get metadata, permissions, validation messages and VID replies for one EDS document by ID. Excludes declaration contents and attachments."
    ),
    tool!(
        documents::get_document_content,
        documents::GetDocument,
        "Read declaration fields in their original VID format by document ID. Automatically resolves the form version. Excludes attachment bytes. Some versions only support get_document metadata."
    ),
    tool!(
        attachments::list_document_attachments,
        documents::GetDocument,
        "List attachment IDs, filenames, hashes and sizes from one EDS document. Only files marked available can be retrieved. Excludes file bytes."
    ),
    tool!(
        attachments::get_document_attachment,
        attachments::GetAttachment,
        "Retrieve one available attachment as an embedded binary resource using its document ID and attachment ID. Maximum file size 4 MiB.",
        attachments::resource_result
    ),
    tool!(
        documents::list_document_states,
        Empty,
        "List EDS document status codes and their Latvian labels. Returns reference data only."
    ),
    tool!(
        organization::list_departments,
        Empty,
        "List registered EDS structural units (struktūrvienības) including registration numbers, types and addresses."
    ),
    tool!(
        organization::list_officials,
        organization::ListOfficials,
        "List EDS officials (amatpersonas) by appointment dates, position, civil servant or acting status. Set current_only to false for past appointments. Results exclude personal identity codes. Requires permission to view officials."
    ),
    tool!(
        payments::get_budget_payment_status,
        reports::ReportDate,
        "Get VID budget payment status on a given date, including tax totals, obligations, future and unallocated payments. Negative balances mean debt, positive balances mean overpayment. Negative assessed amounts are charges, positive amounts are reductions."
    ),
    tool!(
        payments::list_payment_transactions,
        payments::ListPaymentTransactions,
        "List VID assessments and payment transactions by transaction date from 2021-01-01 onward. Optionally filter by obligation document or payment order number. Pass next_offset as offset with the same filters to continue. A full page may be followed by an empty page."
    ),
    tool!(
        organization::list_official_positions,
        organization::ListPositions,
        "Search the Latvian official position dictionary (amatu klasifikators) by code or title. Use the title as the position filter in list_officials."
    ),
    tool!(
        employment::list_dependents,
        Empty,
        "List registered dependents (apgādājamie) and their effective dates."
    ),
    tool!(
        employment::list_employee_work_periods,
        reports::ReportDate,
        "List employee work periods for the configured employer as of a given date."
    ),
    tool!(
        residency::list_residency_certificates,
        residency::Period,
        "List approved tax residency certificates for the selected period, including country, income type and validity dates."
    ),
    tool!(
        employment::list_tax_books,
        employment::ListTaxBooks,
        "List payroll tax books (algas nodokļa grāmatiņas) submitted to the taxpayer. Includes dependents, pension, relief, income tax rate and projected minimum records."
    ),
    tool!(
        taxi::list_taxi_carriages,
        taxi::ListTaxiCarriages,
        "List reported taxi trips for a period with fares, commissions and meter readings. Use next_offset with the same filters to continue."
    ),
];

const VALIDATE: Tool = tool!(
    validation::validate_document,
    validation::ValidateDocument,
    "Start EDS validation only after explicit user confirmation for this document. Never submits. Use get_document for existing results or pending checks. Do not retry automatically."
);

fn available(eds: &Eds) -> impl Iterator<Item = (&'static Tool, bool)> {
    READ_TOOLS
        .iter()
        .map(|tool| (tool, true))
        .chain(eds.validation_enabled().then_some((&VALIDATE, false)))
}

pub(super) fn list(eds: &Eds) -> Value {
    let tools: Vec<_> = available(eds)
        .map(|(tool, read_only)| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": (tool.schema)(),
                "annotations": {"readOnlyHint": read_only}
            })
        })
        .collect();
    json!({"tools":tools})
}

pub(super) fn call(eds: &Eds, params: &Value) -> Result<Value, (i64, String)> {
    let name = params["name"]
        .as_str()
        .ok_or_else(|| (-32602, "Missing tool name".into()))?;
    let (tool, _) = available(eds)
        .find(|(t, _)| t.name == name)
        .ok_or_else(|| (-32602, "Unknown tool".into()))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !args.is_object() {
        return Err((-32602, "Expected an object for arguments".into()));
    }
    Ok((tool.run)(eds, args).unwrap_or_else(
        |error| json!({"content":[{"type":"text","text":error.to_string()}],"isError":true}),
    ))
}

fn json_result(output: impl serde::Serialize) -> Result<Value, Error> {
    let data = serde_json::to_value(output).map_err(|_| Error::InvalidResponse)?;
    let mut result = json!({"content":[{"type":"text","text":data.to_string()}],"isError":false});
    result["structuredContent"] = data;
    Ok(result)
}
