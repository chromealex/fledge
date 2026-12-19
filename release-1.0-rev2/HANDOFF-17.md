# Rev2 handoff 17 — shared interpreter fuel

Added fvm_tick_fuel using same TLS counter as bytecode. Rust interpreter charges function entry and While/For/Each fallback iterations. Added zero-budget failure and unlimited subsequent call regression. Tests not run. Not exact source instruction counting; worker threads, native work, blocking calls and other internal loops remain outside budget. Header conservative wording remains. Need infinite loop regression, longjmp cleanup audit, and performance tests. All changes on rev2.
