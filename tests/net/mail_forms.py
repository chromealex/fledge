"""What tests/net/mail_forms.fdg sent, as Python's email module reads it: mail_forms.py FILE.eml ..., oldest first."""
import email, email.policy, sys

bad = 0


def same(what, got, want):
    global bad
    if got != want:
        bad = 1
        print(f"FAIL {what}:\n  got  {got!r}\n  want {want!r}")


got = []
for name in sys.argv[1:]:
    rcpt, _, data = open(name, "rb").read().partition(b"\r\n")
    m = email.message_from_bytes(data, policy=email.policy.default)
    same(f"line ends of {name}", [x for x in data.split(b"\r\n") if b"\r" in x or b"\n" in x], [])
    same(f"lines of more than 78 bytes in {name}", [x for x in data.split(b"\r\n") if len(x) > 78], [])
    got.append((rcpt[5:].decode(), m, m.get_content()))
rcpt, m, _ = got[0]
same("envelope", rcpt, "<ann@example.com>,<bob@example.com>,<zoe@example.com>,<only@example.com>")
same("sender", str(m["From"]), "Me Too <me@example.com>")
same("names", [(a.display_name, a.addr_spec) for a in m["To"].addresses],
     [("Ann", "ann@example.com"), ("Doe, Bob", "bob@example.com"), ("Zoë", "zoe@example.com"), ("", "only@example.com")])
same("id", m["Message-ID"][-13:], "@example.com>")
_, m, text = got[1]
same("long subject", m["Subject"], " ".join(["Grüße"] * 60))
same("long line", text, " ".join(["wörd"] * 300) + "\r\nend\r\n")
same("many recipients", len(got[2][1]["To"].addresses), 60)
_, m, text = got[3]
same("a subject that looks encoded", m["Subject"], "=?utf-8?B?aGk=?=")
same("line breaks", text, "a\r\nb\r\nc\r\nd\r\n")
same("messages", len(got), 4)
sys.exit(bad)
