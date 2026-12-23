#!/bin/bash
S=/private/tmp/claude-501/s/197626335607/scratchpad/s48; B=/Users/macbookpro/Desktop/projects/projects/target/agents/s48/release/examples/s48_bulk; E=http://127.0.0.1:50971
$S/sp.sh 1 >$S/sp.log 2>&1 & P=$!
trap 'kill $P; wait $P 2>/dev/null' EXIT
for i in {1..60}; do nc -z 127.0.0.1 50971 && break; sleep .5; done; sleep 1
$B $E load 0 130 || { tail -5 $S/sp.log; exit 1; }
cpu(){ ps -o time= -p $P | awk -F'[:.]' '{print ($1*60+$2)*100+$3}'; }
r(){ a=$(cpu); $B $E "$@"; b=$(cpu); echo "     spicedb cpu $(( (b-a)*10 )) ms"; }
#   first spaces per inflight view order
r check 0 5 1 8 all seq   >/dev/null 2>&1
r check 5 10 1 8 all shuffle
r check 15 10 2 8 all shuffle
r check 25 10 8 8 all shuffle
r check 35 10 16 8 all shuffle
r check 45 10 32 8 all shuffle
r check 55 10 64 8 all shuffle
r check 65 10 32 4 all shuffle
r check 75 10 32 1 all shuffle
r check 85 10 1 8 view shuffle
r check 95 10 2 8 view shuffle
r check 105 10 32 8 view shuffle
r check 115 10 1 8 all shuffle
r check 115 10 1 8 all shuffle
