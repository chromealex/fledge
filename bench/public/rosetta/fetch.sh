#!/bin/bash
# Downloads the wikitext of the Rosetta Code task pages used here into upstream/ (not in git).
cd "$(dirname "$0")" && mkdir -p upstream
for f in fdg/*.fdg; do
	t=$(basename "$f" .fdg)
	case $t in Roman_numerals_Encode) p=Roman_numerals/Encode ;; Sorting_algorithms_Quicksort) p=Sorting_algorithms/Quicksort ;; *) p=$t ;; esac
	curl -sL --max-time 30 "https://rosettacode.org/wiki/$p?action=raw" -o "upstream/$t.wiki"
done
