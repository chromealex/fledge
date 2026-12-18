# http: web client and server

Client: any URL, HTTP/1.1 and 2, https, redirects, gzip (libcurl). Server: HTTP/1.1 on
one thread per core, calling a plain function of yours for each request (spec/concurrency.md).

```
struct Request { method: str, url: str, path: str, headers: {str: str}, body: str, timeout: f64 }
struct Response { status: int, headers: {str: str}, body: str }
```

Header names are in lower case. `url` is the whole URL for the client and `/items?id=3` on the server, where
`path` is `/items`. `timeout` is in seconds; 0 is 30. Bodies may hold any bytes.

| Call | Result |
|---|---|
| `http.get(url)` | `Response!` |
| `http.post(url, body, content_type)` | `Response!` |
| `http.request(method, url)` | a `Request` to fill in: `r.headers["authorization"] = "Bearer " + key` |
| `http.send(r)` | `Response!`; an error only when there is no answer, any status is a Response |
| `http.open(r)` | `Stream!` with `status` and `headers`; the body comes in parts |
| `http.read(stream)` | `str!`: the next part, "" at the end; for long answers and server-sent events |
| `http.close(stream)` | ends it |
| `http.serve(port, handler)` | `!`; answers with `fn handler(r: Request) -> Response` until the program ends |
| `http.start(port, handler)` | `Server!` and returns; port 0 takes a free one: `server.port` |
| `http.start_tls(port, cert, key, handler)`, `http.serve_tls(...)` | HTTPS; cert and key are PEM files |
| `http.options()` | `Options`: change fields, then `http.start_with(port, o, handler)` or `http.serve_with` |
| `http.stop(server)` | ends it |
| `http.text(status, body)`, `http.json(status, body)`, `http.html(status, body)` | a Response with that content type |
| `http.query(r, name)` | decoded value of `name` in the query, or ""; `http.decode(s)` decodes `%XX` and `+` |

`Options`: `header_timeout` (10 s for a whole head), `body_timeout` (30 s of silence in a body), `idle_timeout`
(60 s between requests), `max_body` (64 MB, else 413), `threads` (0: one per core), `cert`, `key`.
A late request gets 408 and is closed. TLS (1.2 and 1.3, ALPN http/1.1) needs OpenSSL 3: `brew install openssl@3`,
`apt install libssl3`. The client trusts the system's CAs, or the PEM file in `SSL_CERT_FILE`.

A runtime error in a handler gives a 500 answer and a line on stderr; the server goes on.
It sets `Content-Length`, `Date` and `Connection` itself. It follows RFC 9112 strictly: unclear framing (bare LF,
obs-fold, Content-Length with Transfer-Encoding, no Host in HTTP/1.1) gets 400 and a close. Repeated headers are joined with ", ".

```
use http

fn handle(r: http.Request) -> http.Response {
	if r.method == "POST" && r.path == "/echo" {
		return http.json(200, r.body)
	}
	return http.text(404, "no page " + r.path)
}

fn main() {
	let s = http.start(0, handle)?
	let a = http.post("http://127.0.0.1:" + str(s.port) + "/echo", "{\"n\":1}", "application/json")?
	print(str(a.status) + " " + a.body)      // 200 {"n":1}
	if let x = http.get("http://127.0.0.1:1/") { print(x.status) } else e { print("failed: " + e) }
	http.stop(s)
}
```

The client needs libcurl: part of macOS; Linux `apt install libcurl4`.
