#!/bin/bash
# What is read in pieces must not depend on where the pieces are cut: the same random input, whole and in random
# parts, gives the same result. Needs cc. Usage: tests/pieces.sh
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
san=(-fsanitize=address,undefined -fno-sanitize-recover=undefined)
case "$(uname -s)" in MINGW* | MSYS*) san=() ;; esac
bad=0
# the chunked bodies that the http server takes
{ grep -E '^#define H_(MAX_HEAD|CHUNK_LINE) ' "$here/../std/http.c"
  sed -n -e '/^static const .*h_tchar\[/,/;$/p' -e '/^static int h_token(/,/^}/p' -e '/^static int h_field_value(/,/^}/p' \
      -e '/^static long h_chunks(/,/^}/p' "$here/../std/http.c"; } > "$dir/http_part.c"
cc -O1 -g -Wall -Wno-deprecated-declarations "${san[@]}" -I "$dir" "$here/pieces/chunks.c" -o "$dir/chunks" && "$dir/chunks" || bad=1
# the rows of files that std/csv.c reads
cp "$here/../std/csv.c" "$dir/std_csv.c" # a copy: Windows compilers do not take a path of Git Bash in an #include
cc -O1 -g -Wall "${san[@]}" -I "$dir" "$here/pieces/csv.c" -o "$dir/csv" && "$dir/csv" "$dir/t.csv" || bad=1
[ $bad = 0 ] && echo "pieces: all passed"
exit $bad
