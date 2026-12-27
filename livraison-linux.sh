#!/bin/bash
# Builds what can be given to someone on Linux: dist/<name>-linux-x64.tar.gz. Built on an old system, it runs on the newer ones.
set -e
cd "$(dirname "$0")"
name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1); out="$name-linux-x64"
rm -rf "dist/$out"; mkdir -p "dist/$out"
# No path of this PC in the program.
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f%s' "--remap-path-prefix=$PWD=$name" "--remap-path-prefix=$HOME=~")"
cargo build --release --bin "$name" --target-dir target/livraison
cp "target/livraison/release/$name" "dist/$out/"
strip "dist/$out/$name"
for f in LICENSE LICENCES*.txt LISEZ-MOI.txt LISEZMOI.md README*.md; do if [ -f "$f" ]; then cp "$f" "dist/$out/"; fi; done
if grep -qaF "$HOME/" "dist/$out/$name"; then echo "ECHEC: le programme contient un chemin de ce PC"; exit 1; fi
# SDL2 and curl are looked up at run time: only the C library may be asked for.
if ldd "dist/$out/$name" | grep -vE 'linux-vdso|libc\.so|libm\.so|libgcc_s|ld-linux|libdl|libpthread|librt'; then echo "ECHEC: une bibliotheque de trop"; exit 1; fi
tar -C dist -czf "dist/$out.tar.gz" "$out"
ls -l "dist/$out" "dist/$out.tar.gz"
