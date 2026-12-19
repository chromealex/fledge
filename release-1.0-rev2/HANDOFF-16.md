# Rev2 handoff 16 — bytecode fuel

Added TLS fuel counter in vm.c NEXT dispatch, runtime diagnostic 218, per-program atomic setting and swap/restore around embedded call, C declaration. UINT64_MAX unlimited. Only bytecode dispatches on calling thread are counted; tree fallback, native functions, workers and blocking I/O are not bounded. Not a complete sandbox or timeout. Tests not run; dedicated exhaustion/recovery tests and performance measurement pending. All work on rev2.
