#!/bin/bash
# The llm module against a local mock of the Anthropic and OpenAI APIs (tests/llm/mock.py), in all modes.
# No real provider is called: the base URLs and the key point at the mock. Usage: tests/llm.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
# the http client is not ported to Windows yet (std/http.c), and llm needs it
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/llm.sh: http is not available on Windows yet"; exit 0 ;; esac
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
bad=0
p=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
python3 "$here/llm/mock.py" $p &
pid=$!
for _ in $(seq 100); do python3 -c "import socket; socket.create_connection(('127.0.0.1',$p),timeout=1)" 2>/dev/null && break; sleep 0.1; done
export ANTHROPIC_BASE_URL=http://127.0.0.1:$p ANTHROPIC_API_KEY=test-key OPENAI_BASE_URL=http://127.0.0.1:$p/v1
unset OPENAI_API_KEY LLM_MODEL
f="$here/llm/llm_test.fdg"
"$fledge" test "$f" > "$dir/log" 2>&1 || { echo "FAIL test: $(cat "$dir/log")"; bad=1; }
"$fledge" test --interpret "$f" > "$dir/log" 2>&1 || { echo "FAIL test --interpret: $(cat "$dir/log")"; bad=1; }
python3 "$here/../tools/tests_to_main.py" "$f" "$dir/all.fdg"
"$fledge" run "$dir/all.fdg" > "$dir/run" 2>&1 || { echo "FAIL run: $(cat "$dir/run")"; bad=1; }
"$fledge" run --interpret "$dir/all.fdg" > "$dir/out" 2>&1 && cmp -s "$dir/run" "$dir/out" || { echo "FAIL run --interpret: $(head -c 600 "$dir/out")"; bad=1; }
for mode in "" --release; do
    "$fledge" build $mode "$dir/all.fdg" -o "$dir/all" > "$dir/log" 2>&1 && "$dir/all" > "$dir/out" 2>&1 && cmp -s "$dir/run" "$dir/out" ||
        { echo "FAIL build $mode: $(head -c 600 "$dir/log" "$dir/out")"; bad=1; }
done
# without a key or base URL there is a clear error and no request
out=$(cd "$dir" && printf 'use llm\nfn main() {\n    if let a = llm.ask("hi") { print(a) } else e { print(e) }\n}\n' > nokey.fdg &&
      env -u ANTHROPIC_BASE_URL -u ANTHROPIC_API_KEY -u OPENAI_BASE_URL "$fledge" run nokey.fdg)
[ "$out" = "llm: no API key: set ANTHROPIC_API_KEY or OPENAI_API_KEY, or options.key, or options.base_url for a local server" ] ||
    { echo "FAIL no key: $out"; bad=1; }
# SDK habits point to the module (the second, with the same message, goes into more_lines of the first)
printf 'fn main() {\n    let r = client.messages.create("hi")\n    let s = openai.ChatCompletion.create("x")\n}\n' > "$dir/habit.fdg"
"$fledge" check "$dir/habit.fdg" | grep -q '"more_lines":\[3\]' &&
[ "$("$fledge" check "$dir/habit.fdg" | grep -o '"code":"FDG0003","message":"language models are called through the module llm' | wc -l | tr -d ' ')" = 1 ] ||
    { echo "FAIL habit: $("$fledge" check "$dir/habit.fdg")"; bad=1; }
kill $pid; wait $pid 2>/dev/null; pid=
exit $bad
