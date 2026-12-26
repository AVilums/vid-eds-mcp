# vid-eds-mcp

Unofficial MCP server for Latvia’s State Revenue Service (VID) Electronic Declaration System. Explore forms, read reports and attachments, and prepare drafts. Review and submit documents yourself in EDS.

```sh
cargo install vid-eds-mcp --locked
```

Configure your MCP client to launch `vid-eds-mcp` over stdio with `--env-file` and an absolute path to a private file. Start with an empty file and no inherited `VID_EDS_*` settings to explore the public catalog. For authenticated reads, store the EDS token in that file as `VID_EDS_KEY` without the Bearer prefix.

Draft creation, VID validation and deletion are disabled by default. Keep secrets out of prompts and client configuration. Your client may share sensitive results with a model provider.

[Latvian setup guide](https://github.com/AVilums/vid-eds-mcp#readme) · [Privacy](https://github.com/AVilums/vid-eds-mcp/blob/main/PRIVACY.md)

mcp-name: io.github.AVilums/vid-eds-mcp
