# Rev2 handoff 26 — capability isolation

Program retains original host grant and callback registry snapshots. Reload uses these instead of mutable global defaults, preventing later global registrations/grants from implicitly expanding existing programs. New fledge_compile_isolated accepts explicit capability list and no registered host callbacks. Existing compile still snapshots global defaults. Behavior change: reload cannot introduce newly registered host functions. Not an OS sandbox; capability enforcement and import paths need audit. Tests deferred. All work on rev2.
