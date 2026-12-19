# Rev2 handoff 50 — automatic profile retirement

Retire previous session when a new execution snapshot replaces it and on Program drop. Completed worker buffers freed under task mutex; running tasks marked retired and discard buffers before completion publication. Direct spawn children inherit retirement from registered parent. No new fixed caps. Structured helpers do not propagate parent IDs, so late spawns from helpers can escape retirement; task registry metadata itself is not reclaimed. No change to existing program/worker lifetime contract. Tests deferred. All work on rev2.
