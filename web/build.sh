#!/usr/bin/env bash
# Builds the Eaglercraft Online 26.3 engine for the browser on Linux/macOS (the same steps as
# build.ps1). Needs: rustup, the nightly toolchain with rust-src, and the wasm-bindgen CLI
# at the version Cargo.lock pins (see .github/workflows/deploy.yml for the exact commit).
#   web/build.sh            debug build into web/pkg
#   web/build.sh --release  optimised build (runs wasm-opt when it is on PATH)
#   web/build.sh --wasm64   experimental 64-bit build into web/pkg64
set -euo pipefail
cd "$(dirname "$0")/.."

release=0; wasm64=0
for arg in "$@"; do
  case "$arg" in
    --release) release=1 ;;
    --wasm64) wasm64=1 ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done

toolchain="${RUST_TOOLCHAIN:-nightly}"
profile=$([ $release = 1 ] && echo browser-release || echo browser)
if [ $wasm64 = 1 ]; then
  target=wasm64-unknown-unknown; target_dir=target/browser64; out=web/pkg64; max_mem=17179869184
  extra=' -Zcrate-attr=feature(simd_wasm64) --cfg getrandom_backend="custom"'
else
  target=wasm32-unknown-unknown; target_dir=target/browser; out=web/pkg; max_mem=4294967296; extra=''
fi
simd=$([ $release = 1 ] && echo ' -C target-feature=+simd128' || echo '')

export CARGO_PROFILE_DEV_DEBUG=0
export RUSTFLAGS="-C target-feature=+atomics,+bulk-memory,+mutable-globals -C link-arg=--shared-memory -C link-arg=--import-memory -C link-arg=--max-memory=${max_mem}${simd}${extra}"

cargo "+$toolchain" rustc -p chromium-client --bin chromium-client --target "$target" \
  --profile "$profile" --target-dir "$target_dir" -Z build-std=std,panic_abort \
  --no-default-features --features audio --locked -- \
  -C link-arg=-zstack-size=8388608 -C link-arg=--export=__wasm_init_tls \
  -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base

wasm-bindgen "$target_dir/$target/$profile/chromium-client.wasm" --target web --out-dir "$out" --out-name chromium_client

if [ $release = 1 ] && command -v "${WASM_OPT:-wasm-opt}" >/dev/null; then
  features=(--enable-threads --enable-bulk-memory --enable-simd --enable-mutable-globals --enable-sign-ext
            --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue)
  [ $wasm64 = 1 ] && features+=(--enable-memory64)
  "${WASM_OPT:-wasm-opt}" -O3 -g "${features[@]}" "$out/chromium_client_bg.wasm" -o "$out/chromium_client_bg.wasm"
fi
echo "Built $out. Run: python3 web/dev_server.py   then open http://localhost:8766/"
