#!/usr/bin/env bash
# Requirement 13.1: nothing in the shipped app can make an outbound request.
# Fails when an HTTP client or TLS crate is in the runtime dependency tree (build-time tools such as the
# downloaders in ort-sys and sherpa-onnx-sys do not ship and are not counted).
set -euo pipefail
cd "$(dirname "$0")/../src-tauri"
denied='^(reqwest|ureq|curl|curl-sys|isahc|surf|attohttpc|minreq|hyper-tls|hyper-rustls|native-tls|tokio-native-tls|tokio-rustls|rustls|openssl|openssl-sys|http-client|awc)$'
found=$(cargo tree --edges normal --prefix none | awk '{print $1}' | sort -u | grep -E "$denied" || true)
if [ -n "$found" ]; then
  echo "HTTP client or TLS crates in the runtime dependency tree:" >&2
  echo "$found" >&2
  exit 1
fi
echo "ok: no HTTP client crates in the runtime dependency tree"
