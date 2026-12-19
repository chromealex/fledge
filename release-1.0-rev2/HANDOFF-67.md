# Rev2 handoff 67

Extend existing parameter mutation detection to indexed places and mixed field/index paths. Existing function-return invariant checks now cover syntactically rooted indexed writes, when contracts are enabled. No new syntax or release default changes. Alias writes, local objects, cross-module invariant resolution and arbitrary calls remain incomplete. Tests deferred.
