# vid-eds-mcp

A single Rust binary for Latvia’s VID EDS API. Supports MCP over stdio and authenticated HTTP.

## Run

Build with `cargo build --locked --profile dist`. Configure a private `.env` using `.env.example`. Set `VID_EDS_KEY` for taxpayer requests. Start `target/dist/vid-eds-mcp` for stdio or add `serve` for HTTP at `http://127.0.0.1:8081/mcp`. HTTP requires a separate bearer secret in `VID_EDS_ACCESS_KEY`. Keep the endpoint private.

## Operation interface in 0.3.0

Refresh your MCP client’s tool list after upgrading. The operation interface replaces the individual 0.2 tools. Use the exact method and path template, including literal braces. Pass IDs in `input`.

| Tool | Example arguments |
|---|---|
| `list_operations` | `{"query":"budget","limit":10}` |
| `get_operation` | `{"operation":"GET /api/doc/{id}"}` |
| `execute_read` | `{"operation":"GET /api/doc/{id}","input":{"id":42}}` |
| `preview_action` | `{"operation":"GET /api/doc/{id}/validate","input":{"id":42}}` |
| `execute_action` | Requires the same operation and input, a single-use `preview_id` and explicit `confirm: true`. |

Use `get_operation.input_schema` for the expected input. Reads now use VID parameter and response names. For example, call `execute_read` with

```json
{"operation":"GET /api/doc","input":{"periodsNo":"2025-01-01","periodsLidz":"2025-01-31","izlaistIerakstus":0,"atgrieztIerakstus":10}}
```

For paged reads, copy a non-null `next_offset` into `izlaistIerakstus`. Set `atgrieztIerakstus` to 1–100 (default 10, or 25 for positions). Positions support local substring search via `query`. Officials default to `aktuals: true`. The `limit` argument still applies to `list_operations`.

Top-level arrays appear under `data`. Objects retain their VID keys directly. Lists, reports and document metadata expose only reviewed fields. Version-specific reads return the declaration object with file payloads removed.

Use `local/content`, `local/attachments` and `local/attachment` for automatic version lookup and file handling. Version-specific reads use keys such as `GET /api/doc/mnv6/{id}`.

The server fetches public Swagger 2 documentation from VID without credentials on demand and caches it until restart. A failed fetch can be retried. Ordinary reads require this fetch to succeed. The three local helpers and CLI `status` can run without Swagger. Newly discovered routes have no automatic execution rights.

## Document actions

Actions are disabled by default. Restart after changing flags. **The existing draft flag now covers multiple forms.** Review this setting before upgrading.

- `VID_EDS_ENABLE_DRAFTS=true` permits original draft creation on approved routes that pass schema checks. Use VID property names. For example, preview `POST /api/doc/mnv6` with `{"Gads":2026,"Ceturksnis":1,"Epasts":"test@example.invalid","Talrunis":"00000000","R1_1":100,"R1_2":200,"R1_3":300}` as synthetic input.
- `VID_EDS_ENABLE_VALIDATION=true` permits starting validation of a document. VID uses GET for this action.
- `VID_EDS_ENABLE_SUBMISSION=true` permits `GET /api/doc/{id}/submit` when VID reports `VarIesniegt: true`.
- `VID_EDS_ENABLE_DELETION=true` permits `DELETE /api/doc/{id}` when VID reports `VarDzest: true`.

Any flag exposes `execute_action`. Each permission is checked independently. Authentication lifecycle operations remain unavailable.

### Submission and deletion

For example, call `preview_action` with `{"operation":"GET /api/doc/{id}/submit","input":{"id":42}}`. Enabled previews read current details and the versioned form from VID. Review the taxpayer context, full document, attachments, period and warnings with the user. The preview summary contains metadata and may include sensitive validation messages.

After explicit approval, pass the same operation and input to `execute_action` with the returned `preview_id` and `confirm: true`. The server consumes the preview before rechecking eligibility and comparing the metadata and form, including attachment data returned by VID. Unsupported versions and forms larger than 8 MiB block execution. VID offers no atomic check against concurrent edits. Avoid editing during confirmation.

Submission HTTP 202 starts processing. The server checks details up to three times. A new `Iesniegts` timestamp clears `pending`. Check the status in VID for the filing outcome. Only HTTP 204 confirms deletion. A 403 can mean missing access or a missing document. If an outcome is unknown, check VID before taking further action.

### Draft review

Review the full input, amounts and taxpayer context before confirming. The preview is redacted. A successful local check cannot establish tax correctness or VID acceptance. Missing required property definitions appear in `unresolved_required` and prevent execution. One-use IDs expire after ten minutes, restart or eviction from the 64-entry cache. Never automatically repeat an action. If creation is uncertain, check `GET /api/doc` first.

Both transports limit incoming messages to 1 MiB, including base64 attachments and MCP framing. Keep credentials, taxpayer data and file contents out of logs.

### Draft coverage

Every currently reviewed form version has a synthetic preview case. VID acceptance of these drafts has not been verified. Local checks cover input structure and selected form rules. Verify the form version, reporting period, amounts and taxpayer eligibility before confirming.

- PFPISKv3 and v4 support original submissions only (`IesniegsanasVeids: 1`). Use numeric `ParskMen: 0` for an annual report. PVNv6 and v7 require a month from 1 to 12 or a quarter.
- PVNSv3 deregistration is unsupported because the published reason codes conflict. ANIAv3 requires the rate date and goods group. The server does not look up rates.
- For PVNAv2 use `RefundPeriod.StartDate` and `RefundPeriod.EndDate`. For UINNIv2 use a year and month or a date range. Calendar dates accept YYYY-MM-DD or a midnight timestamp. TSRNv1 uses local timestamps in YYYY-MM-DDTHH:MM:SS format.
