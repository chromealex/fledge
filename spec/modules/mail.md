# mail: sending messages

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Sends plain-text mail through an SMTP server, with TLS (OpenSSL 3, as for `https` servers of `http`) and login
(AUTH PLAIN or LOGIN). The connection is kept for the next message to the same server.

```
struct Server { url: str, user: str, password: str }
struct Message { from: str, to: [str], subject: str, body: str }
```

| Call | Result |
|---|---|
| `mail.send(server, message)` | `!`: fails with the reason, such as a wrong password or an unknown recipient |

- `url`: `smtps://host:465` is TLS from the start; `smtp://host:587` switches to TLS when the server offers it
  (STARTTLS); `smtp://localhost:25` for a local server. `user` "" sends without login.
- The message gets `Date`, `Message-ID`, `From`, `To` and `Subject` headers; a subject that is not plain ASCII is
  encoded, and lines of the body end in `\r\n`. The body is UTF-8 text; one with a line of more than 998 bytes goes in
  base64. Line breaks in addresses and zero bytes anywhere are refused.
- An address is `a@example.com` or `Name <a@example.com>`, with any characters in the name. One address per item of `to`.
- Keep passwords out of the source: read them from the environment or a file.
- One message per call, with a timeout of 30 seconds. HTML, attachments and Cc are not there yet.

```
use mail

fn main() {
	let s = mail.Server { url: "smtps://smtp.example.com:465", user: "me@example.com", password: read_file("smtp.key") }
	let m = mail.Message { from: "me@example.com", to: ["you@example.com"], subject: "Report", body: "All done.\n" }
	if let _ = mail.send(s, m) {
		print("sent")
	} else e {
		print("not sent: "+e)
	}
}
```
