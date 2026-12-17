# Formats a million times in UTC; prints the total length and the last text.
import datetime as dt

total = 0
last = ""
for i in range(1_000_000):
    t = 1_700_000_000_000 + i * 7_919_123
    last = dt.datetime.fromtimestamp(t / 1000, dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S %a %b %j")
    total += len(last)
print(total)
print(last)
