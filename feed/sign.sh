#!/usr/bin/env bash
set -euo pipefail
for artifact in lorica v1; do
  openssl pkeyutl -sign -rawin -inkey <(printf '%s\n' "$LORICA_FEED_SIGNER") \
    -in "$artifact.json" -out "$artifact.sig"
  cat "$artifact.sig" "$artifact.json" > "$artifact.bin"
done
