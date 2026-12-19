# Rev2 handoff 59

Direct user calls map callee parameter effects to caller parameter roots through variable/field/index expressions. Reverse-edge worklist propagates monotone flags through recursion. Diagnostic only: local aliases, indirect calls, expression match bodies and parameter slot conventions require audit; all parameters still may escape. No arena lowering changes, tests or benchmark measurements. All work on rev2.
