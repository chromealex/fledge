# PERF-14

For mode 1 nonnullable nonliteral patterns, forward DFA success/failure answers existence without reverse DFA or capture extraction. Nullable patterns retain UTF-8 empty-match filtering; literals retain existing fast path. DFA exhaustion falls back to existing search (may repeat forward attempt). Tests and measurements deferred. Capture extraction itself unchanged.
