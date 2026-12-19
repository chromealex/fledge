# Rev2 handoff 49 — worker trace lifecycle increment

Merge completed spawn function intervals into Chrome Trace worker lanes, slot-qualified names and exclusive time metadata. Explicit session-filtered reclamation of completed event buffers under task mutex. Existing exported JSON unaffected; running tasks may publish later. No fixed caps. Old sessions not exposed by embedding, automatic reclamation and structured group tracing pending. Tests deferred. All work on rev2.
