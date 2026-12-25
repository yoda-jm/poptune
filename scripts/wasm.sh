#!/bin/sh
# Builds the core for the browser. The wasm32 standard library is fetched once into .toolchain/
# (official archive, checksum verified); nothing is installed on the system.
set -eu
cd "$(dirname "$0")/.."
T=.toolchain
V=$(rustc --version | cut -d' ' -f2)
N=rust-std-$V-wasm32-unknown-unknown
SYS=$PWD/$T/sysroot-$V
if [ ! -d "$SYS/lib/rustlib/wasm32-unknown-unknown/lib" ]; then
  mkdir -p "$T" "$SYS/lib/rustlib"
  U=https://static.rust-lang.org/dist/$N.tar.xz
  [ -f "$T/$N.tar.xz" ] || curl -fsS -o "$T/$N.tar.xz" "$U"
  curl -fsS "$U.sha256" | sed "s# .*#  $T/$N.tar.xz#" | sha256sum -c -
  tar -xJf "$T/$N.tar.xz" -C "$T"
  cp -r "$T/$N/rust-std-wasm32-unknown-unknown/lib/rustlib/wasm32-unknown-unknown" "$SYS/lib/rustlib/"
  # the native libraries stay the system's
  ln -sfn "$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu" "$SYS/lib/rustlib/x86_64-unknown-linux-gnu"
fi
CARGO_ENCODED_RUSTFLAGS="--sysroot=$SYS" cargo build --release -q -p poptune-wasm --target wasm32-unknown-unknown
mkdir -p web/editor/src/gen
cp target/wasm32-unknown-unknown/release/poptune_wasm.wasm web/editor/src/gen/poptune.wasm
ls -l web/editor/src/gen/poptune.wasm
