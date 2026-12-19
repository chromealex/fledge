# PERF-43

Store known path lengths alongside result pointers and expose internal fdg_fs_item_len. Existing fdg_fs_item behavior preserved. No consumer changes yet, so strlen elimination at FFI boundary remains pending. Result table uses more memory per path. PERF-40–42 deferred. Tests and measurements deferred.
