#!/bin/sh
# Fetches the Java/Kotlin libraries the benchmarks use from Maven Central into ~/.cache/fledge-bench/jars
# (FLEDGE_BENCH_JARS) and checks each, also one already there, against the SHA-256 pinned below. bench/langs.py puts
# the jars a program names in its `deps` file on the class path. One line per jar: group path, artifact, version, SHA-256.
# For a new version: take the hash from a second source, not only from the server the jar comes from.
set -e
DIR=${FLEDGE_BENCH_JARS:-$HOME/.cache/fledge-bench/jars}
mkdir -p "$DIR"
sha() { shasum -a 256 "$1" | cut -c1-64; }
while read -r group artifact version want; do
	case "$group" in ''|'#'*) continue ;; esac
	[ ${#want} = 64 ] || { echo "no SHA-256 for $artifact $version" >&2; exit 1; }
	f="$DIR/$artifact-$version.jar"
	if [ -s "$f" ]; then
		[ "$(sha "$f")" = "$want" ] || { echo "checksum differs: $f (delete it to fetch it again)" >&2; exit 1; }
		continue
	fi
	url="https://repo1.maven.org/maven2/$group/$artifact/$version/$artifact-$version.jar"
	curl -fsSL "$url" -o "$f.part"
	[ "$(sha "$f.part")" = "$want" ] || { echo "checksum differs: $url" >&2; rm -f "$f.part"; exit 1; }
	mv "$f.part" "$f"
	echo "$f"
done <<'LIST'
com/fasterxml/jackson/core jackson-core 2.20.1 ffab4d957daa2796cf24cb66d0b78a7090f1bcbe17c3a4578f09affaaf137089
com/fasterxml/jackson/core jackson-databind 2.20.1 34bbeb4526fff4f8565b12106bf85a6afcbae858966d489b54214ac46b2e26e8
com/fasterxml/jackson/core jackson-annotations 2.20 959a2ffb2d591436f51f183c6a521fc89347912f711bf0cae008cdf045d95319
com/fasterxml/jackson/module jackson-module-kotlin 2.20.1 22d28ca992bfb686d8231fb4972edbcfc1976e8dc806a1b7a58f85abcad3d69c
org/jetbrains/kotlin kotlin-reflect 2.5.0 ab765c9368e133d98b6de21f90c629248733b1a844147d0631321e4a79d8ca75
org/xerial sqlite-jdbc 3.51.1.0 29eda0d1e5ab235b0f1baad05c531106c59c4a72c92a51a4b9c1a4e4c84abffe
org/apache/commons commons-csv 1.14.1 32be0e1e76673092f5d12cb790bd2acb6c2ab04c4ea6efc69ea5ee17911c24fe
commons-io commons-io 2.22.0 2b9a7b1f726fb86216dbd2c8321eabe0221dbd5b1be81c18e1cb53811b104758
commons-codec commons-codec 1.23.0 47504a3ce71d73a1b0af07675546b8d8c5af87f82ef12b6381f9eb3c17dd5a5b
LIST
