#!/usr/bin/env bash
set -euo pipefail
tag=${1:?usage: check-release-version.sh <tag>}
want=${tag#v}
cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
root_npm=$(jq -r .version package.json)
ui_npm=$(jq -r .version ui/package.json)
tauri_version=$(jq -r .version src-tauri/tauri.conf.json)
for pair in \
  "Cargo.toml:$cargo_version" \
  "package.json:$root_npm" \
  "ui/package.json:$ui_npm" \
  "src-tauri/tauri.conf.json:$tauri_version"; do
  name=${pair%%:*}
  got=${pair#*:}
  if [ "$got" != "$want" ]; then
    echo "error: $name has $got but the tag says $want" >&2
    exit 1
  fi
done
echo "versions agree on $want"
