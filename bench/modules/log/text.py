# Logs 200,000 messages with a field to a file (logging; a quarter left out by the level); prints the number of lines.
import logging, sys

path = sys.argv[1] + "/text.log"
logging.basicConfig(filename=path, filemode="w", level=logging.INFO, format="%(asctime)s %(levelname)-5s %(message)s")
log = logging.getLogger()
for i in range(200000):
    if i % 4 == 0:
        log.debug("skipped %d", i)
    else:
        log.info("request done n=%d", i)
logging.shutdown()
print(sum(1 for _ in open(path)))
