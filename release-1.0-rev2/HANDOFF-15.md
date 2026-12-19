# Rev2 handoff 15 — sandbox input budget

Added per-program atomic aggregate string argument budget, checked before runtime arena allocation. Finite budgets require explicit lengths for non-null strings. Default unlimited preserves behavior. C API fledge_set_input_limit. This is not a heap, CPU, instruction or output limit; host pointer validity remains caller responsibility. Tests not run; dedicated regression tests pending. Next: test boundary/aggregate cases and implement VM fuel with safe error cleanup. All changes on rev2.
