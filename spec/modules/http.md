# http: web client and server

Client: requests to any URL, HTTP/1.1 and 2, https, redirects, gzip (libcurl from the system). Server: HTTP/1.1 on
one thread per core, calling a plain function of yours for each request (spec/concurrency.md).

```
struct Request { method: str, url: str, path: str, headers: {str: str}, body: str, timeout: float }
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
| `http.stop(server)` | ends it |
| `http.text(status, body)`, `http.json(status, body)`, `http.html(status, body)` | a Response with that content type |
| `http.query(r, name)` | decoded value of `name` in the query, or ""; `http.decode(s)` decodes `%XX` and `+` |

A runtime error in a handler gives a 500 answer and a line on stderr; the server goes on.
It sets `Content-Length`, `Date` and `Connection` itself. For TLS put a proxy such as Caddy in front.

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

Needs libcurl for the client: part of macOS; Linux `apt install libcurl4`. `FLEDGE_HTTP_THREADS` sets the
number of server threads.
