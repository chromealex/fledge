# Rev2 handoff 54 — structured helper timing

VM getter enables save/restore of event callback and context. Non-owner structured group helpers collect independent function intervals and merge saturating completed-call/inclusive/exclusive totals into shared session under queue lock, then free temporary buffers. Public idle-only totals query. No fixed caps. Individual helper intervals are not retained or exported; legacy pool function tracing and error-path audit remain pending. Tests deferred. All work on rev2.
