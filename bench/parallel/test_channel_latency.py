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

    @unittest.skipUnless(latency.os.name == "posix", "uses child CPU counters")
    def test_process_cpu_is_a_delta_per_child(self):
        import json
        from types import SimpleNamespace
        from unittest.mock import Mock, patch
        header = "capacity messages gap_ms samples p50_ns p95_ns p99_ns"
        output = "\n".join([header, *[" ".join(map(str, case)) + " 10 20 30" for case in latency.CASES]])
        counters = (SimpleNamespace(ru_utime=i / 4, ru_stime=i / 8) for i in itertools.count())
        manifest, out = Mock(), Mock()
        manifest.read_text.return_value = '{"sha256": {}}'
        with patch.object(latency, "manifest", return_value=manifest), \
                patch.object(latency, "fingerprints", return_value={}), \
                patch.object(latency.subprocess, "check_output", return_value=output), \
                patch.object(latency.platform, "platform", return_value="test"), \
                patch("resource.getrusage", side_effect=counters), patch("builtins.print"):
            latency.measure(1, out, latency.ALL_PROGRAMS)
        rounds = json.loads(out.write_text.call_args[0][0])["rounds"]
        self.assertEqual(len(rounds), 13)
        for run in rounds:
            self.assertEqual(run["process"], {name: dict(user_ms=250, system_ms=125)
                                              for name in latency.ALL_PROGRAMS})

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
