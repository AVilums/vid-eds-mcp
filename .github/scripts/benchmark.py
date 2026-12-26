"""Measure sequential local MCP round trips without VID credentials."""

import argparse
import http.client
import json
import math
import os
import platform
import secrets
import statistics
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path
from subprocess import PIPE, Popen

ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / "target/dist" / ("vid-eds-mcp.exe" if os.name == "nt" else "vid-eds-mcp")
WARMUP = 25


def packet(method, **params):
    return json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()


def connect(stack, binary, transport):
    # Isolate both the environment and working directory from real EDS settings.
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
    command = [binary]
    if transport == "http":
        env.update(VID_EDS_BIND="127.0.0.1:0", VID_EDS_ACCESS_KEY=secrets.token_hex(32))
        command.append("serve")
    cwd = stack.enter_context(tempfile.TemporaryDirectory())
    proc = stack.enter_context(Popen(command, cwd=cwd, env=env, stdin=PIPE, stdout=PIPE, stderr=PIPE))
    stack.callback(proc.terminate)
    if transport == "stdio":
        def send(data, notify=False):
            proc.stdin.write(data + b"\n")
            proc.stdin.flush()
            return b"" if notify else proc.stdout.readline()
    else:
        banner = proc.stderr.readline().decode().strip()
        if not banner.startswith("Serving MCP on 127.0.0.1:"):
            raise RuntimeError("HTTP server did not start")
        conn = http.client.HTTPConnection(banner.split()[-1], timeout=5)
        stack.callback(conn.close)
        headers = {"Authorization": "Bearer " + env["VID_EDS_ACCESS_KEY"], "Content-Type": "application/json"}

        def send(data, notify=False):
            conn.request("POST", "/mcp", data, headers)
            reply = conn.getresponse()
            if reply.status != (202 if notify else 200):
                raise RuntimeError(f"HTTP {reply.status}")
            return reply.read()

    hello = packet("initialize", protocolVersion="2025-06-18", capabilities={},
                   clientInfo={"name": "local-benchmark", "version": "1"})
    if "result" not in json.loads(send(hello)):
        raise RuntimeError("MCP initialization failed")
    if send(b'{"jsonrpc":"2.0","method":"notifications/initialized"}', notify=True):
        raise RuntimeError("Unexpected notification response")
    return send


def measure(send, name, request, count, expected):
    samples = []
    for i in range(-WARMUP, count):
        start = time.perf_counter_ns()
        reply = send(request)
        elapsed = time.perf_counter_ns() - start
        message = json.loads(reply)
        result = message.get("result")
        if message.get("id") != 1 or not isinstance(result, dict) or result.get("isError"):
            raise RuntimeError(f"Invalid MCP response for {name}")
        if result != expected.setdefault(name, result):
            raise RuntimeError(f"Inconsistent replies for {name}")
        if i >= 0:
            samples.append(elapsed / 1000)
    return statistics.median(samples), sorted(samples)[math.ceil(count * 0.95) - 1]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--samples", type=int, default=1000)
    args = parser.parse_args()
    if args.samples < 1:
        parser.error("--samples must be positive")
    if not args.binary.is_file():
        parser.error("Build with cargo build --locked --profile dist or specify --binary")
    cases = {
        "ping": packet("ping"),
        "tools/list": packet("tools/list"),
        "get_operation": packet("tools/call", name="get_operation", arguments={"operation": "local/content"}),
    }
    print(f"""## Local MCP latency

{platform.system()} {platform.machine()} · Python {platform.python_version()} · {WARMUP} warmups and {args.samples} sequential requests per case.

Round trips over stdio and authenticated loopback HTTP. Excludes startup, VID and model calls. Runner performance may vary.

| Transport | Request | Median (µs) | p95 (µs) |
| --- | --- | ---: | ---: |""")
    expected = {}
    for transport in ("stdio", "http"):
        with ExitStack() as stack:
            send = connect(stack, args.binary.resolve(), transport)
            for name, request in cases.items():
                median, p95 = measure(send, name, request, args.samples, expected)
                print(f"| {transport} | `{name}` | {median:.1f} | {p95:.1f} |")
    if len(expected["tools/list"]["tools"]) != 4:
        raise RuntimeError("Expected read-only mode")
    if expected["get_operation"]["structuredContent"]["operation"] != "local/content":
        raise RuntimeError("Unexpected helper schema")
