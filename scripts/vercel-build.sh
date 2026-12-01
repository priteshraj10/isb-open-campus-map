#!/usr/bin/env bash
# Vercel build: install Rust, re-bake both campuses natively, and build the WebAssembly engine.
# The committed web/data bundles are a fallback, so the site still deploys if a Rust step fails.
set -uo pipefail

if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
rustup target add wasm32-unknown-unknown

echo "--- baking campus scenes"
cargo run --release -p campus-bake -- web/campuses.json --web web/data \
  || echo "bake failed; using committed web/data"

echo "--- building the WebAssembly engine"
if ! command -v wasm-pack >/dev/null; then
  curl -sSf https://rustwasm.github.io/wasm-pack/installer/init.sh | sh
fi
if wasm-pack build crates/campus-wasm --release --target web --out-dir ../../web/pkg --no-typescript; then
  rm -f web/pkg/.gitignore web/pkg/package.json web/pkg/README.md
else
  echo "wasm build failed; the in-browser rebuild feature will be unavailable"
fi
exit 0
