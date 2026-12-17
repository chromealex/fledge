# Logs 200,000 messages with a field to a file as JSON lines (logging with a JSON formatter); prints the number of lines.
import json, logging, sys


class Json(logging.Formatter):
    def format(self, r):
        return json.dumps({"time": self.formatTime(r), "level": r.levelname.lower(), "msg": r.getMessage(), "n": str(r.n)})


path = sys.argv[1] + "/json.log"
h = logging.FileHandler(path, "w")
h.setFormatter(Json())
log = logging.getLogger()
log.addHandler(h)
log.setLevel(logging.INFO)
for i in range(200000):
    log.warning('slow "request"', extra={"n": i})
logging.shutdown()
print(sum(1 for _ in open(path)))
