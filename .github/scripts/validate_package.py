"""Check the Cargo and MCP Registry metadata together. Requires Python 3.11+."""

import json
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[2]
crate = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]
server = json.loads((root / "server.json").read_bytes())
packages = [p for p in server["packages"] if p["registryType"] == "cargo"]
if len(packages) != 1 or packages[0]["identifier"] != crate["name"]:
    raise SystemExit(f"Expected one Cargo package named {crate['name']} in server.json")
if not crate["version"] == server["version"] == packages[0]["version"]:
    raise SystemExit("Cargo, server and package versions must match")
if server["repository"]["url"] != crate["repository"]:
    raise SystemExit("MCP and Cargo repository URLs must match")
marker = f"mcp-name: {server['name']}"
if marker not in (root / crate["readme"]).read_text(encoding="utf-8").splitlines():
    raise SystemExit(f"Missing visible ownership marker in {crate['readme']}: {marker}")
print(f"Verified {server['name']} v{crate['version']}")
