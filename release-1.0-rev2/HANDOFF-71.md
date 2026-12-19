# Rev2 handoff 71

Text CSV readers use a null handle rather than opening an empty filesystem path. Empty unquoted fields use the empty literal instead of slicing. Native read closes files on allocation failure and embedded NUL, preserving errno on read/allocation failures. No benchmark changes. Tests and measurements deferred; no claim of RSS improvement. Streaming arena retention remains unresolved.
