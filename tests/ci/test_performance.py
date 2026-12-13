"""Fail-closed comparison checks using a reduced real Gungraun capture."""
import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("compare", ROOT / "tools/ci/perf_compare.py")
compare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compare)


class CounterContract(unittest.TestCase):
    def setUp(self):
        self.records = [json.loads(line) for line in (
            ROOT / "tests/ci/fixtures/performance.jsonl").read_text().splitlines()]

    def encoded(self):
        return "\n".join(json.dumps(r) for r in self.records)

    def test_real_complete_capture(self):
        self.assertEqual(compare.counters(self.encoded(), True).keys(), compare.EXPECTED)

    def test_empty_runner_cannot_pass(self):
        with self.assertRaises(ValueError):
            compare.counters("")

    def test_missing_scenario_cannot_pass(self):
        self.records.pop()
        with self.assertRaises(ValueError):
            compare.counters(self.encoded(), True)

    def test_duplicate_cannot_replace_missing_scenario(self):
        self.records[-1] = self.records[0]
        with self.assertRaises(ValueError):
            compare.counters(self.encoded(), True)

    def test_missing_base_cannot_pass(self):
        del self.records[0]["profiles"][0]["data"]["total"]["metrics"]["Ir"]["values"]["old"]
        with self.assertRaises(ValueError):
            compare.counters(self.encoded(), True)

    def test_nonpositive_counter_cannot_pass(self):
        self.records[0]["profiles"][0]["data"]["total"]["metrics"]["Ir"]["values"]["new"] = 0
        with self.assertRaises(ValueError):
            compare.counters(self.encoded(), True)
