"""Fixed blind-test regression gate (WBQ.1): Top-1 accuracy + P50/P99 latency."""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys


def percentile(values: list[float], pct: float) -> float:
    if not values:
        raise ValueError("latency sample list must not be empty")
    ordered = sorted(values)
    idx = max(0, min(len(ordered) - 1, math.ceil((pct / 100.0) * len(ordered)) - 1))
    return float(ordered[idx])


def evaluate_gate(
    baseline_doc: dict,
    observations: list[dict],
) -> tuple[bool, dict]:
    """Compare observed blind-test outputs against frozen baseline & thresholds."""
    cases = baseline_doc["cases"]
    if not cases:
        raise ValueError("baseline cases must not be empty")
    obs_by_input = {row["input"]: row for row in observations}
    hits = 0
    latencies: list[float] = []
    misses: list[dict] = []

    for case in cases:
        key = case["input"]
        expected = case["expected"]
        row = obs_by_input.get(key)
        if row is None:
            misses.append({"input": key, "expected": expected, "got": None})
            continue
        got = row.get("top1")
        if got == expected:
            hits += 1
        else:
            misses.append({"input": key, "expected": expected, "got": got})
        for sample in row.get("key_ms", []):
            latencies.append(float(sample))

    top1 = hits / len(cases)
    p50 = percentile(latencies, 50.0) if latencies else float("inf")
    p99 = percentile(latencies, 99.0) if latencies else float("inf")

    thr = baseline_doc["thresholds"]
    base = baseline_doc["baseline"]
    reasons: list[str] = []
    if top1 < float(thr["min_top1_accuracy"]):
        reasons.append(f"top1 {top1:.4f} < min_top1_accuracy {thr['min_top1_accuracy']:.4f}")
    if (float(base["top1_accuracy"]) - top1) > float(thr["max_top1_drop"]):
        reasons.append(
            f"top1 drop {float(base['top1_accuracy']) - top1:.4f} > max_top1_drop {thr['max_top1_drop']:.4f}"
        )
    if p50 > float(thr["max_p50_ms"]):
        reasons.append(f"p50 {p50:.3f}ms > max_p50_ms {thr['max_p50_ms']:.3f}ms")
    if p99 > float(thr["max_p99_ms"]):
        reasons.append(f"p99 {p99:.3f}ms > max_p99_ms {thr['max_p99_ms']:.3f}ms")

    report = {
        "ok": not reasons,
        "cases": len(cases),
        "hits": hits,
        "top1_accuracy": round(top1, 4),
        "top1_delta": round(top1 - float(base["top1_accuracy"]), 4),
        "p50_ms": round(p50, 3) if math.isfinite(p50) else None,
        "p99_ms": round(p99, 3) if math.isfinite(p99) else None,
        "misses": misses,
        "reasons": reasons,
    }
    return (not reasons), report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WBQ.1 blind-test regression gate")
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--observations", required=True, type=Path)
    args = parser.parse_args(argv)

    baseline = json.loads(args.baseline.read_text(encoding="utf-8"))
    observations = json.loads(args.observations.read_text(encoding="utf-8"))
    ok, report = evaluate_gate(baseline, observations)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
