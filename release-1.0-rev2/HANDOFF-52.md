# Rev2 handoff 52 — reference-counted profile context

Heap session context owned by embedding snapshot, retained by spawned tasks, borrowed by joined structured groups. Atomic retirement and reference release; late task completion discards retired event buffers. TLS context restored after calls and helper work. Allocation failure falls back to numeric session mechanism. No new fixed caps. Legacy pool propagation, metadata reclamation, refcount overflow audit and full error-path lifetime verification pending. Tests deferred. All work on rev2.
