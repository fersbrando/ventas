#!/bin/sh
# Compila Ventas para Windows desde Linux. Deja entrega/ventas-windows-x64.zip.
# Usa el MinGW del sistema o, si no hay, el que esté descomprimido en .herramientas/mingw.
set -eu
cd "$(dirname "$0")/.."
M="$PWD/.herramientas/mingw/usr/bin"; X=x86_64-w64-mingw32
if ! command -v $X-gcc >/dev/null; then
    [ -d "$M" ] || { echo "Falta MinGW: sudo apt install gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64"; exit 1; }
    for p in gcc g++; do [ -e "$M/$X-$p" ] || ln -s "$X-$p-win32" "$M/$X-$p"; done
    export PATH="$M:$PATH"
fi
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$X-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="--remap-path-prefix=$PWD=ventas --remap-path-prefix=$HOME=/"
cargo build --release --target x86_64-pc-windows-gnu "${@:--pventas}"
[ $# -gt 0 ] && exit 0
rm -rf target/zip; mkdir -p target/zip/Ventas entrega
cp target/x86_64-pc-windows-gnu/release/ventas.exe target/zip/Ventas/
[ -f docs/manual.pdf ] && cp docs/manual.pdf target/zip/Ventas/
rm -f entrega/ventas-windows-x64.zip
(cd target/zip && python3 -m zipfile -c ../../entrega/ventas-windows-x64.zip Ventas)
ls -lh entrega/ventas-windows-x64.zip
