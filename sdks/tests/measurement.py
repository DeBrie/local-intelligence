"""Summarize on-device timing and battery counter samples without synthetic power estimates."""

from math import ceil
from statistics import median


def percentiles(values):
    ordered = sorted(values)
    if not ordered:
        return None
    return {"median": median(ordered), "p95": ordered[ceil(len(ordered) * 0.95) - 1]}


def summarize(phase, emulator, stopped):
    records = phase["requests"]
    samples = phase["samples"]
    elapsed = phase["elapsedMs"] / 1000
    latency = [r["latencyMs"] for r in records]
    points = [
        s.get("thermalStatus") for s in samples if s.get("thermalStatus") is not None
    ]
    temperatures = [s["batteryC"] for s in samples if "batteryC" in s]
    result = {
        "requests": len(records),
        "requestsPerSec": len(records) / elapsed if elapsed else None,
        "latencyMs": percentiles(latency),
        "firstDeltaMs": percentiles(
            [r["firstDeltaMs"] for r in records if "firstDeltaMs" in r]
        ),
        "peakThermalStatus": max(points, default=None),
        "peakBatteryC": max(temperatures, default=None),
    }
    if len(records) >= 10:
        window = len(records) // 5
        result.update(
            firstFifthMedianMs=median(latency[:window]),
            lastFifthMedianMs=median(latency[-window:]),
        )
    if emulator:
        return dict(result, energyUnavailable="emulator")
    if stopped:
        return dict(result, energyUnavailable="stopped")
    if len(samples) < 2:
        return dict(result, energyUnavailable="insufficient-samples")
    seconds = (samples[-1]["elapsedMs"] - samples[0]["elapsedMs"]) / 1000
    if seconds < 30:
        return dict(result, energyUnavailable="short-phase")
    if any(p.get("plugged") != 0 or p.get("batteryStatus") != 3 for p in samples):
        return dict(result, energyUnavailable="not-continuously-discharging")
    # BatteryManager reports remaining energy in nWh, remaining charge in µAh.
    for field in ("energyNwh", "chargeUah"):
        readings = [s.get(field, 0) for s in samples]
        if min(readings) <= 0 or any(a < b for a, b in zip(readings, readings[1:])):
            continue
        loss = readings[0] - readings[-1]
        if not loss:
            continue
        if field == "chargeUah":
            mv = [s.get("voltageMv", 0) for s in samples]
            if min(mv) <= 0:
                continue
            loss *= median(mv)
        mwh = loss / 1e6
        return dict(
            result, energySource=field, deviceMwh=mwh, deviceMeanW=mwh * 3.6 / seconds
        )
    return dict(result, energyUnavailable="counter-unavailable-or-unreliable")


def annotate(report):
    report.pop("deviceDeltaMeanW", None)
    for phase in ("load", "baseline"):
        if phase in report:
            report[phase]["summary"] = summarize(
                report[phase], report["emulator"], report["stopReason"] != "complete"
            )
    load = report.get("load", {}).get("summary", {})
    base = report.get("baseline", {}).get("summary", {})
    if load.get("energySource") and load["energySource"] == base.get("energySource"):
        samples = report["load"]["samples"] + report["baseline"]["samples"]
        if len({(s.get("interactive"), s.get("powerSave")) for s in samples}) == 1:
            report["deviceDeltaMeanW"] = load["deviceMeanW"] - base["deviceMeanW"]
    return report
