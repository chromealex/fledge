#!/bin/sh
# Fetches the Java/Kotlin libraries the benchmarks use from Maven Central into ~/.cache/fledge-bench/jars
# (FLEDGE_BENCH_JARS), checking each against the .sha1 Maven Central publishes. bench/langs.py puts the jars a
# program names in its `deps` file on the class path. One line per jar: group path, artifact, version.
set -e
DIR=${FLEDGE_BENCH_JARS:-$HOME/.cache/fledge-bench/jars}
mkdir -p "$DIR"
while read -r group artifact version; do
	case "$group" in ''|'#'*) continue ;; esac
	f="$DIR/$artifact-$version.jar"
	[ -s "$f" ] && continue
	url="https://repo1.maven.org/maven2/$group/$artifact/$version/$artifact-$version.jar"
	curl -fsSL "$url" -o "$f.part"
	want=$(curl -fsSL "$url.sha1" | cut -c1-40)
	have=$(shasum -a 1 "$f.part" | cut -c1-40)
	[ "$want" = "$have" ] || { echo "checksum differs: $url" >&2; rm -f "$f.part"; exit 1; }
	mv "$f.part" "$f"
	echo "$f"
done <<'LIST'
com/fasterxml/jackson/core jackson-core 2.20.1
com/fasterxml/jackson/core jackson-databind 2.20.1
com/fasterxml/jackson/core jackson-annotations 2.20
com/fasterxml/jackson/module jackson-module-kotlin 2.20.1
org/jetbrains/kotlin kotlin-reflect 2.5.0
org/xerial sqlite-jdbc 3.51.1.0
org/apache/commons commons-csv 1.14.1
commons-io commons-io 2.22.0
commons-codec commons-codec 1.23.0
LIST
