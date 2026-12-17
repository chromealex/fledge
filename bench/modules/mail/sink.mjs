// A local SMTP server for the mail benchmark: accepts every message and keeps nothing. Usage: node sink.mjs PORT
import net from "node:net";
net.createServer((c) => {
  c.setNoDelay(true);
  c.write("220 sink\r\n");
  let buf = "", data = false;
  c.on("data", (d) => {
    buf += d.toString("latin1");
    let out = "";
    for (;;) {
      if (data) {
        const end = buf.indexOf("\r\n.\r\n");
        if (end < 0) break;
        buf = buf.slice(end + 5); data = false; out += "250 ok\r\n"; continue;
      }
      const i = buf.indexOf("\r\n");
      if (i < 0) break;
      const cmd = buf.slice(0, i).toUpperCase(); buf = buf.slice(i + 2);
      if (cmd.startsWith("EHLO")) out += "250-sink\r\n250 8BITMIME\r\n";
      else if (cmd === "DATA") { out += "354 go\r\n"; data = true; }
      else if (cmd === "QUIT") { c.end("221 bye\r\n"); return; }
      else out += "250 ok\r\n";
    }
    if (out) c.write(out);
  });
  c.on("error", () => {});
}).listen(parseInt(process.argv[2]), "127.0.0.1");
