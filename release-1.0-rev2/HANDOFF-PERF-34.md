# PERF-34

Walk allocation failures and size overflows now propagate ENOMEM through recursive frames, close open directory handles, free heap entry tables and discard partial public results. Preserve existing behavior for unreadable nested directories. fs_list and readdir error handling are separate pending work. PERF-33 deferred. Tests and measurements deferred.
