#!/usr/bin/env bash
# Build the Rust side: bake the campus scene natively into public/data and compile the
# WebAssembly engine into public/pkg. Used by `npm run build:all`, Vercel and CI.
# The committed public/data bundle is a fallback, so a failed Rust step never breaks the site.
set -uo pipefail
cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || echo "could not add the wasm32 target"

echo "--- baking the campus scene"
cargo run --release -p campus-bake -- config/campuses.json --web public/data \
  || echo "bake failed; keeping the committed public/data"

echo "--- building the WebAssembly engine"
if ! command -v wasm-pack >/dev/null; then
  curl -sSf https://rustwasm.github.io/wasm-pack/installer/init.sh | sh
fi
if wasm-pack build crates/campus-wasm --release --target web --out-dir ../../public/pkg --no-typescript; then
  rm -f public/pkg/.gitignore public/pkg/package.json public/pkg/README.md
else
  echo "wasm build failed; the in-browser rebuild feature will be unavailable"
fi
exit 0
