# Rev2 implementation handoff 01

Branch: claude/rev2-release-acceptance. Stage 24 preparation, chosen as independent of active compiler branches.

Added tools/release_evidence.py and tools/test_release_evidence.py. Validator requires evidence for all 24 stages, five desktop targets and 24 hours of clean fuzzing, tied to the exact Git HEAD; rejects tracked dirty trees. JSON input is an object with commit, stages (keys 01–24), desktop_platforms (linux-x64, linux-arm64, macos-arm64, macos-x64, windows-x64), and fuzz. Each stage/platform row has status=pass, commit and evidence string; fuzz has commit, clean_seconds, unresolved_findings and evidence string. Output is JSON and exit status 0/1.

Run `python3 -m unittest discover -s tools -p test_release_evidence.py` then `python3 tools/release_evidence.py /path/to/evidence.json`.

Limitations: validates evidence declarations, not authenticity or actual CI artifacts; no publication or tag action; owner approval remains external. Tests added but not executed in this session. No merge until full suite passes. Next: connect evidence to actual CI artifacts and add release workflow gate; avoid conflicts with release-extras.

Observed main CI: run 50351508295 pending; previous run 50312881920 failed. Do not treat main as green.
