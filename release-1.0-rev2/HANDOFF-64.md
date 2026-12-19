# Rev2 handoff 64 — open visibility

Remove underscore visibility filtering in module lookup, private diagnostic, field access, struct construction, function-valued field calls and enum variant visibility. Existing names unchanged; underscore is ordinary naming convention. Update module regression expectations. Capabilities and ordinary type/constant checks unchanged. Optional invariant enforcement is not implemented here. Audit remaining tooling/spec references and run full tests before acceptance. All work on rev2.
