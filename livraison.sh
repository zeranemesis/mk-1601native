#!/bin/bash
# Builds what can be given to someone: dist/mk-1601native.zip. Run it with Git Bash.
set -e
cd "$(dirname "$0")"
rm -rf dist; mkdir -p dist/mk-1601native
# No DLL to install, and no path of this PC in the program.
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f%s\x1f%s' '-Ctarget-feature=+crt-static' "--remap-path-prefix=$(cygpath -w "$PWD")=mk-1601native" "--remap-path-prefix=$(cygpath -w ~)=~")"
cargo build --offline --release --target-dir target/livraison
cp target/livraison/release/mk-1601native.exe LISEZMOI.md LICENSE LICENCES.txt dist/mk-1601native/
if grep -qaiE "$(id -un)|VCRUNTIME140" dist/mk-1601native/mk-1601native.exe; then echo "ECHEC: le programme contient un nom de session ou demande une DLL"; exit 1; fi
(cd dist && /c/Windows/System32/tar.exe -a -cf mk-1601native.zip mk-1601native && sha256sum mk-1601native.zip | tee mk-1601native.zip.sha256)
ls -l dist/mk-1601native dist/mk-1601native.zip
