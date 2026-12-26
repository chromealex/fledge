# websocket: live connections

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Two-way messages over one connection (RFC 6455, `ws://` and `wss://`), for chats, live updates and games. The server runs a
function of yours for each connection, on a thread of its own, as long as the connection lives
(spec/concurrency.md). Clients connect with `websocket.connect`.

| Call | Result |
|---|---|
| `websocket.serve(port, handler)` | `!`; runs `fn handler(ws: websocket.Socket)` per connection until the program ends |
| `websocket.start(port, handler)` | `Server!` and returns; port 0 takes a free one: `server.port` |
| `websocket.start_tls(port, cert, key, handler)`, `serve_tls` | the same with TLS (`wss://`); cert and key are PEM files |
| `websocket.stop(server)` | takes no new connections; open ones go on until their handlers return |
| `websocket.connect(url)` | `Socket!` to `ws://host:port/path` or `wss://...` |
| `websocket.receive(ws)` | `str!`: the next message, text or binary; the error "closed" when the other side closed |
| `websocket.send(ws, text)` | `!`: a text message (UTF-8) |
| `websocket.send_bytes(ws, data)` | `!`: a binary message, any bytes |
| `websocket.is_open(ws)` | bool |
| `websocket.close(ws)` | closes a connection made with `connect`; a handler closes by returning |

- Several tasks may use one socket, for example one that receives and one that sends: each message goes to one of them
  whole. After `websocket.close`, or when the handler has returned, the others get the error "closed".
- Pings are answered, messages in parts are joined. A message may have up to 16 MB.
- Text must be UTF-8: `send` fails with other bytes (use `send_bytes`), and a text message that came with them closes the
  connection (code 1007).
- A runtime error in a handler closes its connection (code 1011) and is written to stderr; the server goes on. FDG1033 ends the program, see `fledge spec http`.
- Each connection is a thread: fine for some thousands of open sockets. Handlers share nothing, so a chat
  that passes messages between users needs a store such as `sqlite`, or one process per room.
- TLS needs OpenSSL 3, as in `http`; `wss://` clients trust the system's CAs, or the PEM file in `SSL_CERT_FILE`.

```
use websocket

fn echo(ws: websocket.Socket) {
	while websocket.is_open(ws) {
		if let m = websocket.receive(ws) {
			if let _ = websocket.send(ws, "echo: "+m) {} else { return }
		}
	}
}

fn main() {
	let s = websocket.start(0, echo)?
	let c = websocket.connect("ws://127.0.0.1:"+str(s.port)+"/")?
	websocket.send(c, "hi")?
	print(websocket.receive(c)?)     // echo: hi
	websocket.close(c)
	websocket.stop(s)
}
```
