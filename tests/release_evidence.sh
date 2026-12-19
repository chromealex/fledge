#!/bin/bash
# tools/release_evidence.py: proof of another commit, changed logs, failed runs and missing items are refused, and
# the checklist release-1.0-rev2/ACCEPTANCE.json has every acceptance line of the roadmap.
out=$(python3 "$(dirname "$0")/../tools/test_release_evidence.py" 2>&1) || { echo "FAIL release_evidence: $out"; exit 1; }
echo "release evidence: all passed"
