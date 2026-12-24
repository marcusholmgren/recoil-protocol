#!/usr/bin/env bash
# Builds dist/ for publishing, without local paths (and so the username) in the WASM.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
cd "$root"

# rustc uses the last prefix that matches, so the most specific ones come last.
# Cargo separates encoded flags with the 0x1f character, which allows spaces in paths.
flags=(
  "--remap-path-prefix=$HOME=/home"
  "--remap-path-prefix=$cargo_home=/cargo"
  "--remap-path-prefix=$root=/recoil-protocol"
)
CARGO_ENCODED_RUSTFLAGS="$(IFS=$'\x1f'; echo "${flags[*]}")"
export CARGO_ENCODED_RUSTFLAGS

trunk build --release

for path in "$HOME" "$cargo_home" "$root"; do
  if grep -rlaF -- "$path" dist; then
    echo "error: the files above contain the local path $path" >&2
    exit 1
  fi
done
echo "dist/ is ready and contains no local paths."
