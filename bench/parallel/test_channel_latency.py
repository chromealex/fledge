"""Check the channel RTT comparison without timing any subprocess."""
import itertools
import re
import unittest

if __package__:
    from . import channel_latency as latency
else:
    import channel_latency as latency


class ChannelLatency(unittest.TestCase):
    def test_scenarios_match_both_programs(self):
        for source in (latency.FDG, latency.GO, *latency.EXTRA_SOURCES):
            calls = re.findall(r"^\s*probe\(([0-9, ]+)\)", source.read_text(encoding="utf-8"), re.MULTILINE)
            self.assertEqual(tuple(tuple(map(int, call.split(","))) for call in calls), latency.CASES)

    def test_order(self):
        orders = latency.launch_orders()
        self.assertCountEqual(orders, itertools.permutations(latency.PROGRAMS))
        for first, second in zip(orders[::2], orders[1::2]):
            self.assertEqual(first, second[::-1])

    def test_six_columns_are_balanced(self):
        names = latency.ALL_PROGRAMS
        orders = latency.launch_orders(names)
        self.assertEqual(len(set(orders)), 12)
        for name in names:
            self.assertCountEqual([row.index(name) for row in orders], list(range(6)) * 2)
        for a, b in itertools.combinations(names, 2):
            self.assertEqual(sum(row.index(a) < row.index(b) for row in orders), 6)

    def test_reject_incomparable_rows(self):
        header = "capacity messages gap_ms samples p50_ns p95_ns p99_ns"
        lines = [header, *[" ".join(map(str, case)) + " 10 20 30" for case in latency.CASES]]
        good = "\n".join(lines)
        self.assertEqual(latency.parse(good)[0]["p99_ns"], 30)
        for bad in (good.replace("p99_ns", "p99_us"), "\n".join(lines[:-1]),
                    good.replace("5000", "5001"), good.replace("10 20 30", "10 29 28"),
                    good.replace("10 20 30", "0 0 0"), good + "\nextra"):
            with self.assertRaises(ValueError):
                latency.parse(bad)

    def test_skip_warmup_and_compare_like_rounds(self):
        def sample(i, fledge, go):
            return dict(round=i, results={
                name: [dict.fromkeys(latency.PERCENTILES, go if name == "Go" else fledge)
                       for _ in latency.CASES] for name in latency.PROGRAMS
            })
        rows = latency.summarize([sample(0, 1000, 2000), sample(1, 2, 4), sample(2, 6, 6)])
        self.assertEqual(rows[0]["median"]["Fledge fast"]["p99_ns"], 4)
        self.assertEqual(rows[0]["median"]["Go"]["p99_ns"], 5)
        self.assertEqual(rows[0]["p99_wins_vs_go"], {"Fledge fast": 1, "Fledge release": 1})


if __name__ == "__main__":
    unittest.main()
