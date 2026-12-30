#!/bin/sh
# La versione minima di Rust: scritta una volta sola in Cargo.toml e presa da lì
# da tutti i crate. Stampa «versione=X.Y»; esce con errore se un crate non la usa.
set -eu
cd "$(dirname "$0")/../.."
v=$(sed -n 's/^rust-version = "\([0-9.]*\)"$/\1/p' Cargo.toml)
[ -n "$v" ] || { echo "manca rust-version in Cargo.toml" >&2; exit 1; }
for c in crates/*/Cargo.toml; do
  grep -q '^rust-version\.workspace = true$' "$c" || { echo "$c: manca rust-version.workspace = true" >&2; exit 1; }
done
echo "versione=$v"
