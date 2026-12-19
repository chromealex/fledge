#!/bin/bash
# Writes stream.fdg and stream.c for tests/com.sh: ISequentialStream (System.Com), called and implemented in Fledge.
set -e
cd "$(dirname "$0")"
FLEDGE=${FLEDGE:-../../target/release/fledge}
WINMD=${WINMD:-$(bash ../../tools/winmd.sh)}
"$FLEDGE" bind stream.fdg --winmd "$WINMD" --impl ISequentialStream
