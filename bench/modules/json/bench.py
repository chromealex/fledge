"""Benchmark of the module json: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = '10.5 MB, an array of 32,000 user records (gen.py). parse: into dynamic values, then sums. read: straight into structs (json.read([User], text), serde derive; classes or structs filled from parsed values in the interpreters). write: read into structs, then write compact JSON. Lua has no JSON library. Other compiled languages (bench/langs.py): C# System.Text.Json (JsonDocument for parse; records with a source-generated context for read/write, so the same code runs under NativeAOT); Java Jackson 2.20 (readTree; records); Kotlin Jackson with jackson-module-kotlin (data classes); Go encoding/json (into any; structs); Swift Foundation (JSONSerialization; JSONDecoder/JSONEncoder with Codable, encode(to:) written out so that a missing note is written as null); Zig std.json (Value; parseFromSlice into structs; Stringify), with std.heap.smp_allocator. Times are whole processes, so JVM and .NET start-up and JIT warm-up count. '
run(os.path.dirname(os.path.abspath(__file__)), "json", NOTES)
