# http: web client and server

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Client: HTTP/1.1, https (OpenSSL 3), redirects, gzip, kept connections; proxies (`http_proxy`, `https_proxy`,
`all_proxy`), other schemes, https on Windows and `FLEDGE_HTTP_LIBCURL=1` go through libcurl. Server: HTTP/1.1 on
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
| `http.read(stream)` | `str!`: the next part, "" at the end; for long answers (see below) and server-sent events |
| `http.close(stream)` | ends it |
| `http.keep(stream)` | a stream that a handler, task or part of `parallel` opens is closed when that work ends; keep leaves it open until `close` |
| `http.serve(port, handler)` | `!`; answers with `fn handler(r: Request) -> Response` until the program ends |
| `http.start(port, handler)` | `Server!` and returns; port 0 takes a free one: `server.port` |
| `http.start_tls(port, cert, key, handler)`, `http.serve_tls(...)` | HTTPS; cert and key are PEM files |
| `http.response(status, body, content_type)` | a Response of any type |
| `http.options()` | `Options`: change fields, then `http.start_with(port, o, handler)` or `http.serve_with` |
| `http.stop(server)` | ends it |
| `http.text`, `http.json`, `http.html` `(status, body)` | a Response with that content type |
| `http.query(r, name)` | decoded value of `name` in the query, or ""; `http.decode(s)` decodes `%XX` and `+` |

`Options`: `header_timeout` (10 s per head), `body_timeout` (30 s of silence), `idle_timeout` (60 s), `max_body`
(64 MB, else 413), `threads` (0: one per core), `cert`, `key`. A late request gets 408. After an answer
that ends the connection the server reads and drops what the client still sends, so that the answer arrives: until
2 s of silence, 30 s at most, and for 256 connections per thread (then the oldest is closed).
TLS 1.2/1.3 needs OpenSSL 3
(`brew install openssl@3`, `apt install libssl3`, Windows: spec/modules/README.md); the client trusts the system's CAs or `SSL_CERT_FILE`.

A loop over `http.read` that uses each part and lets it go, such as `fs.append(path, part)?`, needs some tens
of MB, however long the answer. For now it keeps all of them until it ends when it calls a function value
(a callback) with the part, or when it splits parts into lines under `--interpret`.

Several tasks may use one `Stream`: each part goes to one of them, and after `http.close` the others get "".

A runtime error in a handler gives 500 and a line on stderr; the server goes on. Only a bad memory
access (FDG1033, from C code) ends the program, as nothing in memory is sure after it: run servers under something that
restarts them (systemd, launchd, a container). The server sets `Content-Length`, `Date`
and `Connection`. Unclear framing (RFC 9112: bare LF, obs-fold, Content-Length with Transfer-Encoding, no Host)
gets 400 and a close. Repeated headers are joined with ", ".

```
use http

fn handle(r: http.Request) -> http.Response {
	if r.path=="/echo" { return http.json(200, r.body) }
	return http.text(404, "no page "+r.path)
}

fn main() {
	let s = http.start(0, handle)?
	let a = http.post("http://127.0.0.1:"+str(s.port)+"/echo", "{\"n\":1}", "application/json")?
	print(str(a.status)+" "+a.body)          // 200 {"n":1}
	http.stop(s)
}
```

The client needs libcurl: part of macOS; Linux `apt install libcurl4`; Windows `libcurl-x64.dll` from curl.se on PATH
(Git for Windows has one too).
