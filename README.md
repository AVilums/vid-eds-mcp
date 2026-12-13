# vid-eds-mcp

A local Rust MCP server over stdio. The first tool, `list_get_operations`, searches the GET paths and summaries in a VID EDS Swagger export. It does not execute those operations, access taxpayer records or transmit an API key.

## Run

Optionally save the JSON specification from [VID Swagger](https://eds.vid.gov.lv/api/help/index) locally. Set `VID_EDS_SPEC_FILE` to its absolute path in the MCP client's environment or a working-directory `.env`.

    cargo build --locked
    VID_EDS_SPEC_FILE=/path/to/swagger.json target/debug/vid-eds-mcp

Configure your MCP client to launch the binary with no arguments. It waits for MCP messages on stdin. For a synthetic example use `tests/fixtures/spec.json`.

Without a file the catalogue requests [the public specification](https://eds.vid.gov.lv/api/help/docs/default). Redirects are disabled and specs are capped at 16 MiB. GET paths can include actions such as submission. The catalogue never executes them.

The second tool, `list_document_states`, accepts no parameters. It sends `VID_EDS_KEY` as a Bearer token to GET /api/doc/states. Provide the token without the Bearer prefix. No token exchange is performed. VID returns an array of integer Key and string Value pairs, mapped to id and name.

Search with optional `query` (case-insensitive substring) and `offset` (zero-based). Results contain `total` and up to 25 entries sorted by path. Published paths do not imply account permissions.

## Development

Run `cargo test --locked` for the offline stdio test. Add typed operations in `src/eds/endpoints/` and MCP handlers in `src/tools/`. Verify authentication and response shape before implementing account reads.
