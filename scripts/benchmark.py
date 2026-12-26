"""Measure sequential local MCP round trips. No VID credentials or third-party packages."""

import argparse
import http.client
import json
import math
import os
import platform
import secrets
import statistics
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target" / "dist" / ("vid-eds-mcp.exe" if os.name == "nt" else "vid-eds-mcp")
WARMUP = 25


def packet(method, **params):
    return json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()


@contextmanager
def session(binary, transport):
    http_mode = transport == "http"
    token = secrets.token_hex(32)
    # Pass only OS essentials. In particular, never inherit VID_EDS_* or load a real .env.
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
    command = [binary]
    if http_mode:
        env.update(VID_EDS_BIND="127.0.0.1:0", VID_EDS_ACCESS_KEY=token)
        command.append("serve")
    with tempfile.TemporaryDirectory() as cwd, subprocess.Popen(
        command, cwd=cwd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:
        conn = None
        try:
            if http_mode:
                banner = proc.stderr.readline().decode().strip()
                if not banner.startswith("Serving MCP on 127.0.0.1:"):
                    raise RuntimeError("HTTP server did not start")
                conn = http.client.HTTPConnection(banner.split()[-1], timeout=5)
                headers = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}

                def send(data):
                    conn.request("POST", "/mcp", data, headers)
                    response = conn.getresponse()
                    if response.status not in (200, 202):
                        raise RuntimeError(f"HTTP {response.status}")
                    return response.read()
            else:
                def send(data):
                    proc.stdin.write(data + b"\n")
                    proc.stdin.flush()
                    return proc.stdout.readline()

            hello = packet("initialize", protocolVersion="2025-06-18", capabilities={},
                           clientInfo={"name": "local-benchmark", "version": "1"})
            if "result" not in json.loads(send(hello)):
                raise RuntimeError("MCP initialization failed")
            notice = b'{"jsonrpc":"2.0","method":"notifications/initialized"}'
            if http_mode:
                if send(notice):
                    raise RuntimeError("Unexpected notification response")
            else:
                proc.stdin.write(notice + b"\n")
                proc.stdin.flush()
            yield send
        finally:
            if conn:
                conn.close()
            proc.terminate()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--samples", type=int, default=1000)
    args = parser.parse_args()
    if args.samples < 1:
        parser.error("--samples must be positive")
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error("Build with cargo build --locked --profile dist or specify --binary")
    cases = {
        "ping": packet("ping"),
        "tools/list": packet("tools/list"),
        "get_operation": packet("tools/call", name="get_operation",
                                arguments={"operation": "local/content"}),
    }
    print("## Local MCP latency\n")
    print(f"{platform.system()} {platform.machine()} · Python {platform.python_version()} · "
          f"{WARMUP} warmups and {args.samples} sequential requests per case.\n")
    print("Round trips over stdio and authenticated loopback HTTP. "
          "Excludes startup, VID and model calls. Runner performance may vary.\n")
    print("| Transport | Request | Median (µs) | p95 (µs) |")
    print("| --- | --- | ---: | ---: |")
    expected = {}
    for transport in ("stdio", "http"):
        with session(binary, transport) as send:
            for name, request in cases.items():
                samples = []
                for i in range(-WARMUP, args.samples):
                    start = time.perf_counter_ns()
                    reply = send(request)
                    elapsed = time.perf_counter_ns() - start
                    message = json.loads(reply)
                    result = message.get("result")
                    if message.get("id") != 1 or not isinstance(result, dict) or result.get("isError"):
                        raise RuntimeError(f"{transport} {name} failed")
                    if name == "tools/list" and len(result["tools"]) != 4:
                        raise RuntimeError("Expected read-only mode")
                    if name == "get_operation" and result["structuredContent"]["operation"] != "local/content":
                        raise RuntimeError("Unexpected helper schema")
                    if result != expected.setdefault(name, result):
                        raise RuntimeError(f"Inconsistent replies for {name}")
                    if i >= 0:
                        samples.append(elapsed / 1000)
                p95 = sorted(samples)[math.ceil(len(samples) * 0.95) - 1]
                print(f"| {transport} | `{name}` | {statistics.median(samples):.1f} | {p95:.1f} |")


if __name__ == "__main__":
    main()
