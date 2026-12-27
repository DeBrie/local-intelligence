import unittest

from measurement import annotate, percentiles, summarize


def phase(energy=9000000, charge=5000):
    records = [{"latencyMs": n, "firstDeltaMs": n / 2} for n in range(1, 21)]
    samples = [
        {
            "elapsedMs": n * 15000,
            "plugged": 0,
            "batteryStatus": 3,
            "thermalStatus": n,
            "batteryC": 28 + n,
            "interactive": True,
            "powerSave": False,
            "voltageMv": 4000,
            "energyNwh": 12000000000 - energy * n,
            "chargeUah": 3000000 - charge * n,
        }
        for n in range(3)
    ]
    return {"elapsedMs": 30000, "requests": records, "samples": samples}


class MeasurementTests(unittest.TestCase):
    def test_summary(self):
        r = summarize(phase(), False, False)
        self.assertEqual(r["peakThermalStatus"], 2)
        self.assertEqual(r["peakBatteryC"], 30)
        self.assertEqual(r["latencyMs"], {"median": 10.5, "p95": 19})
        self.assertEqual(r["firstDeltaMs"]["p95"], 9.5)
        self.assertEqual((r["firstFifthMedianMs"], r["lastFifthMedianMs"]), (2.5, 18.5))
        self.assertEqual(r["energySource"], "energyNwh")
        self.assertEqual(r["deviceMwh"], 18)
        self.assertAlmostEqual(r["deviceMeanW"], 2.16)
        self.assertIsNone(percentiles([]))

    def test_charge_counter(self):
        p = phase(energy=0)
        self.assertEqual(summarize(p, False, False)["deviceMwh"], 40)
        del p["samples"][1]["voltageMv"]
        self.assertNotIn("deviceMwh", summarize(p, False, False))

    def test_exclusions(self):
        for emulated, stopped in [(True, False), (False, True)]:
            self.assertNotIn("deviceMwh", summarize(phase(), emulated, stopped))
        for change in (
            {"plugged": 1},
            {"batteryStatus": 2},
            {"energyNwh": 0, "chargeUah": 0},
            {"energyNwh": 13000000000, "chargeUah": 4000000},
        ):
            p = phase()
            p["samples"][1].update(change)
            self.assertNotIn("deviceMwh", summarize(p, False, False))
        p = phase()
        p["samples"].pop()
        self.assertEqual(summarize(p, False, False)["energyUnavailable"], "short-phase")

    def test_comparable_baseline(self):
        report = {
            "load": phase(),
            "baseline": phase(4500000),
            "emulator": False,
            "stopReason": "complete",
        }
        report["baseline"]["requests"] = []
        self.assertAlmostEqual(annotate(report)["deviceDeltaMeanW"], 1.08)
        for change in (
            {"interactive": False},
            {"powerSave": True},
            {"energyNwh": 0},
        ):
            varied = dict(report, baseline=phase())
            varied["baseline"]["samples"][1].update(change)
            self.assertNotIn("deviceDeltaMeanW", annotate(varied))
