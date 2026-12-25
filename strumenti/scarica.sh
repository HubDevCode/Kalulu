# scarica <indirizzo> <sha256> <file>: una volta sola, e solo se è proprio quello.
scarica() {
  [ -f "$3" ] || { mkdir -p "$(dirname "$3")"; curl -fsSL -o "$3.part" "$1"; mv "$3.part" "$3"; }
  echo "$2  $3" | sha256sum -c --quiet - || { rm -f "$3"; echo "impronta sbagliata: $1" >&2; return 1; }
}
