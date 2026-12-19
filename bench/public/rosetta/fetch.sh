#!/bin/bash
# Downloads the wikitext of the Rosetta Code task pages used here into upstream/ (not in git), each at the revision
# that revisions.json names, so that tokens.py counts the same text.
cd "$(dirname "$0")" && mkdir -p upstream
python3 -I -c 'import json; [print(t, v["revision"]) for t, v in json.load(open("revisions.json")).items()]' |
while read -r t rev; do
	curl -sSfL --max-time 30 "https://rosettacode.org/w/index.php?oldid=$rev&action=raw" -o "upstream/$t.wiki" || echo "FAIL $t"
done
