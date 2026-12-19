# PERF-04

PNG encoding adopts stbi_write_png_to_mem output directly (vendored stb uses default malloc/free), removing the intermediate callback allocation and full encoded buffer copy. Add encode descriptor allocation and stride overflow checks. Compression level, filters, API and benchmark workload unchanged. Final copy into Fledge array remains. Tests and measurements deferred; no speedup claimed.
