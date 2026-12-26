# vid-eds-mcp

Connect an MCP client to Latvia’s VID EDS API. Search the operation catalog, read reports and declarations, retrieve attachments, or preview a draft. The server runs as one Rust binary over stdio or authenticated HTTP.

**Start read-only.** All three actions are disabled by default. You can explore the public catalog and preview a synthetic draft with an empty environment file.

## First run

Download the archive for your system and `SHA256SUMS` from the [latest release](https://github.com/AVilums/vid-eds-mcp/releases/latest). Choose Linux x86-64, Windows x86-64, or macOS for Apple Silicon (`aarch64`) or Intel (`x86_64`). Verify the archive’s SHA-256 against its entry and extract it. The executable is `vid-eds-mcp` or `vid-eds-mcp.exe` on Windows.

To build from source with stable Rust, run `cargo build --locked --profile dist`. The binary is in `target/dist/`.

1. Run `./vid-eds-mcp --version` from the executable’s directory.
2. Create a private environment file outside the repository. You can start with an empty file or copy [.env.example](.env.example). Keep credentials out of prompts and client configuration.
3. Configure your MCP client to launch the executable over stdio. Replace both paths in this example with absolute paths on your machine.

```json
{
  "mcpServers": {
    "vid-eds": {
      "command": "/absolute/path/vid-eds-mcp",
      "args": ["--env-file", "/absolute/path/vid-eds.env"]
    }
  }
}
```

With no command the server waits for MCP messages on stdin. The process environment takes precedence over the file. Omitting `--env-file` loads `.env` from the working directory if present. Restart the server after changing settings.

### Try it without taxpayer data

Ask your client to run these two prompts in order. Both use VID’s public Swagger catalog, fetched on demand and cached for the process lifetime.

> Find MNv6 using list_operations. Inspect POST /api/doc/mnv6 with get_operation. Show the required fields and whether draft creation is enabled.

> Use preview_action for POST /api/doc/mnv6 with exactly this synthetic input. Show any warnings and stop after the preview.

```json
{"Gads":2026,"Ceturksnis":1,"Epasts":"test@example.invalid","Talrunis":"00000000","R1_1":100,"R1_2":200,"R1_3":300}
```

With defaults, expect `enabled: false` and `preview_id: null`. Change `Ceturksnis` to `5` to check the error path. The preview should identify the invalid field. Keep these sample values out of real filings.

### Check the VID connection

Set `VID_EDS_KEY` in the private file to your EDS bearer token, without the `Bearer` prefix. Run the following from the binary directory.

```sh
./vid-eds-mcp --env-file /absolute/path/vid-eds.env status
```

The command prints the number of document states returned by VID. Each taxpayer report and action has its own permissions. To check the MCP connection after restarting, ask the client to call `execute_read` with `{"operation":"GET /api/doc/states","input":{}}`.

## Working with operations

| Tool | How to use it |
| --- | --- |
| `list_operations` | Search with `query`. Pass `next_offset` back as `offset` for another page. The default is 25 entries, maximum 100. |
| `get_operation` | Copy an exact operation key. Inspect `access`, `enabled` and `input_schema`. Keep VID’s field names and capitalization. |
| `execute_read` | Provide an operation and an input object. Use `{}` for an empty input. For paged VID reads pass `next_offset` as `izlaistIerakstus`. A null offset ends pagination. |
| `preview_action` | Check a draft’s declared structure or preview a document action. Review the full input and any `unresolved_required` warnings. VID determines business validity. |
| `execute_action` | Available when at least one action is enabled. Requires the exact operation and input, a single-use `preview_id` and `confirm: true` after explicit user approval. |

For a document ID returned by `GET /api/doc`, use `local/content` to resolve its version automatically and omit file bytes. Use `local/attachments` to list metadata, then `local/attachment` with the same `id` and a returned `attachment_id` to fetch an available file as an embedded resource.

The request limit is 1 MiB. Document reads accept up to 8 MiB from VID and return up to 2 MiB of filtered form JSON. Individual file downloads are limited to 4 MiB decoded. Reports, declarations and attachments can contain personal data. Choose a client and model appropriate for that data.

## Optional HTTP transport

Set `VID_EDS_ACCESS_KEY` to a separate random secret of at least 32 printable ASCII characters without spaces. For example, generate one with `openssl rand -hex 32`. Keep the EDS credential on the server.

```sh
./vid-eds-mcp --env-file /absolute/path/vid-eds.env serve
```

Connect to `http://127.0.0.1:8081/mcp` using the access key as the HTTP bearer token. Every client with this key uses the same server-side VID identity and enabled actions. Keep the listener on loopback for local testing. For a reverse proxy, use HTTPS and set `VID_EDS_PUBLIC_HOST` to the forwarded hostname including any nonstandard port. `VID_EDS_BIND` selects the listening IP and port.

From a source checkout, `docker compose --env-file /absolute/path/vid-eds.env up --build` also serves HTTP on loopback. Compose requires both keys and forwards the draft and validation switches only.

## From draft to filing

After reviewing the input, create the draft and keep the returned document ID. If validation is enabled, preview and confirm validation separately. Check the document status and resolve errors before filing. When it is ready, open [VID EDS](https://eds.vid.gov.lv/), review the document and submit it yourself.

The catalog may list VID’s submit endpoint as unsupported. The old `VID_EDS_ENABLE_SUBMISSION` flag is ignored by this build. Remove it from older configurations and restart the updated server.

## Enabling actions

Set only the flags you need to the literal value `true` and restart the server.

| Environment variable | Permission |
| --- | --- |
| `VID_EDS_ENABLE_DRAFTS` | Create a draft from a supported form |
| `VID_EDS_ENABLE_VALIDATION` | Request VID validation of an existing document |
| `VID_EDS_ENABLE_DELETION` | Delete an eligible document |

Enabled deletion previews read the current document and its contents. Execution checks eligibility and compares the document again. Preview IDs expire after ten minutes, belong to one process and can be evicted when more than 64 reviews are outstanding. Review a fresh preview after any change or restart.

If an action times out, returns `pending: true` or reports an uncertain outcome, check the document in VID before taking further action. Never automatically repeat an action.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| `status` works but discovery fails | Discovery uses a separate public VID endpoint. Retry a read later if it times out. Restart to refresh an already cached catalog. |
| HTTP client gets 401 | Check the MCP bearer against `VID_EDS_ACCESS_KEY`. An EDS 401 inside a tool result points to `VID_EDS_KEY`. |
| EDS returns 403 or 429 | Check the operation’s VID permissions for 403. For 429, observe the reported wait time before retrying a read. |
| An action is absent or disabled | Check its flag, the selected process and the operation’s current schema. A supported route still needs VID permission. |
