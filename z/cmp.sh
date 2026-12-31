# zeros in random expressions: release builds against the interpreter. cmp.sh FLEDGE NAME SEEDS
bad=0
for s in $(seq 1 $3); do python3 z/zgen.py $s | tr -d '\r' > zr.fdg; $1 run --interpret zr.fdg | tr -d '\r' > zr.i; $1 build --release zr.fdg -o zr.exe > zr.e 2>&1 || { echo "SIGN no build: $(head -c 300 zr.e)"; continue; }
  ./zr.exe | tr -d '\r' > zr.b; grep "^	print" zr.fdg > zr.p; n=$(paste -d'|' zr.i zr.b zr.p | awk -F'|' '$1"x" != $2"x"' | tee zr.d | wc -l); echo "$(wc -l < zr.b) $n" >> zr.sum.$2; [ $n -gt 0 ] && head -2 zr.d | sed "s/^/SIGN   $2 seed $s: /" | cut -c1-200; done | head -12
awk -v w="$2" "{t+=\$1; n+=\$2} END{print \"SIGN \" w \": \" t+0 \" results, \" n+0 \" differ\"}" zr.sum.$2
