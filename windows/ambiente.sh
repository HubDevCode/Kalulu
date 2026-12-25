# Da caricare con `source`: strumenti per compilare Kalulu per Windows da Linux.
export WINDOWS_TARGET=x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_INCREMENTAL=0

# scarica <indirizzo> <sha256> <file>: una volta sola, e solo se è proprio quello.
scarica() {
  [ -f "$3" ] || { mkdir -p "$(dirname "$3")"; curl -fsSL -o "$3.part" "$1"; mv "$3.part" "$3"; }
  echo "$2  $3" | sha256sum -c --quiet - || { rm -f "$3"; echo "impronta sbagliata: $1" >&2; return 1; }
}
