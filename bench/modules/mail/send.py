"""Sends N messages to the SMTP server at URL with smtplib, over one connection. Usage: send.py URL N"""
import smtplib, sys
from email.message import EmailMessage

host, port = sys.argv[1].removeprefix("smtp://").split(":")
n = int(sys.argv[2])
with smtplib.SMTP(host, int(port)) as s:
    for i in range(n):
        m = EmailMessage()
        m["From"], m["To"], m["Subject"] = "me@example.com", "you@example.com", f"Report {i}"
        m.set_content("Hello,\nthe numbers are in.\n")
        s.send_message(m)
print(n)
