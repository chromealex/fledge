# PERF-19

For finite values strictly within ±1e15, convert once to long and compare round-trip to detect integral values, reusing conversion for formatting. Avoid floor/abs calls; nonintegral values still use str(f). Existing NaN/infinity handling and threshold unchanged. This assumes ordinary truncating float-to-long conversion; verify language conversion behavior and output parity before acceptance. Tests and measurements deferred. Single-pass parsing remains pending.
