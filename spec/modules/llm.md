# llm: language models

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Anthropic (default model `claude-opus-5-5`) or OpenAI-compatible servers (OpenAI, ollama, llama.cpp).

```
struct Message { role: str, content: str, calls: [ToolCall], call_id: str, error: bool, raw: str }
struct Usage { input_tokens: int, output_tokens: int }
struct ToolCall { id: str, name: str, input: str }       // input: JSON text
struct Tool { name: str, description: str, schema: str, run: fn(str) -> str! }
struct Reply { text: str, calls: [ToolCall], stop: str, usage: Usage, model: str, raw: str }
```

`usage`: `input_tokens`, `output_tokens`. `stop`: "end", "tools", "length", "refusal".
`llm.options()`: `provider` ("anthropic", "openai"), `model`, `key`, `base_url`, `system`, `max_tokens`, `effort`,
`schema` (JSON Schema of the reply text), `tools`, `timeout` (s), `retries` (2), `max_turns` (20), `headers`,
`fallback` (Anthropic; "" is off; "default" or a model name answers a refusal again with another model).
Defaults: ANTHROPIC_API_KEY, OPENAI_API_KEY, ANTHROPIC_BASE_URL, OPENAI_BASE_URL (ollama: `http://localhost:11434/v1`), LLM_MODEL.

| Call | Result |
|---|---|
| `llm.ask(prompt)` | `str!` |
| `llm.chat(msgs, o)` | `Reply!`: the next turn |
| `llm.stream(msgs, o, on_text)` | `Reply!`; calls `fn(str)` with each piece of text |
| `llm.run(msgs, o)` | `Reply!`: chat, run the tools called, repeat; adds the turns to msgs |
| `llm.user(s)`, `llm.assistant(s)`, `llm.system(s)` | a Message |
| `llm.message(reply)`, `llm.result(call, text)` | the reply as a Message; the answer to a call |
| `llm.tool(name, description, schema, run)` | a Tool; an error of run goes to the model |
| `llm.field(json, path)` | `"items.0.name"`: a string decoded, else JSON; "" if missing (or `json.read(Args, input)`) |
| `llm.is_json(s)` | bool |

429, 5xx and lost connections are retried (`retry-after`, else 0.5 s, 1 s, 2 s). Errors: `anthropic: 401 authentication_error: ...`.

```
use llm

fn main() {
	let o = llm.options()
	o.tools = [llm.tool("get_weather", "Weather of a city", "{\"type\":\"object\"}", x => "sunny")]
	let r = llm.run([llm.user("Weather in Paris?")], o)?
	print(r.text)
	llm.stream([llm.user("A haiku")], llm.options(), t => print(t))?
}
```
