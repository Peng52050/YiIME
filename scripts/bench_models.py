#!/usr/bin/env python3
"""Repeatable local evaluation harness for YiIME's 7 cataloged language models.

Supports ``--dry-run`` so CI and pre-commit checks can verify catalog parsing,
metric schema, and report formatting without requiring 600+ MB model weights.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CATALOG = REPO_ROOT / "assets" / "catalog" / "models" / "index.json"


def load_catalog(path: Path) -> list[dict[str, Any]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    models = data.get("models", [])
    if not isinstance(models, list) or not models:
        raise ValueError(f"catalog {path} has no models list")
    return models


def load_corpus(path: Path | None) -> list[tuple[str, str]]:
    if path is None:
        return [
            ("nihaoshijie", "你好世界"),
            ("jintiantianqizhenhao", "今天天气真好"),
            ("shurufa", "输入法"),
        ]
    pairs: list[tuple[str, str]] = []
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t", 1)
        if len(parts) == 2:
            pairs.append((parts[0].strip(), parts[1].strip()))
    if not pairs:
        raise ValueError(f"corpus {path} yielded zero tab-separated samples")
    return pairs


def evaluate_models(
    models: list[dict[str, Any]],
    corpus: list[tuple[str, str]],
    models_dir: Path | None,
    dry_run: bool,
) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    for entry in models:
        model_id = str(entry["id"])
        variant = (entry.get("variants") or [{}])[0]
        size_mb = round(int(variant.get("bytes", 0)) / (1024 * 1024), 1)
        installed_path = (models_dir / model_id) if models_dir else None
        present = bool(installed_path and installed_path.exists())
        row: dict[str, Any] = {
            "id": model_id,
            "name": entry.get("name", model_id),
            "engine": entry.get("engine", "unknown"),
            "version": entry.get("version", ""),
            "disk_mb": size_mb,
            "samples": len(corpus),
            "status": "dry-run" if dry_run else ("present" if present else "missing"),
            "top1_accuracy": None,
            "p50_ms": None,
            "p95_ms": None,
            "rss_mb": None,
        }
        if not dry_run and present:
            t0 = time.perf_counter()
            # Placeholder hook: invoke local evaluator binary when integrated.
            row["p50_ms"] = round((time.perf_counter() - t0) * 1000.0, 3)
        results.append(row)
    return results


def format_markdown(rows: list[dict[str, Any]]) -> str:
    header = "| Model ID | Engine | Version | Disk (MB) | Status | Top1 | p50 (ms) | p95 (ms) | RSS (MB) |"
    sep = "| :--- | :--- | :--- | ---: | :--- | ---: | ---: | ---: | ---: |"
    lines = [header, sep]
    for r in rows:
        lines.append(
            f"| `{r['id']}` | `{r['engine']}` | `{r['version']}` | {r['disk_mb']:.1f} | "
            f"{r['status']} | {r['top1_accuracy'] if r['top1_accuracy'] is not None else '-'} | "
            f"{r['p50_ms'] if r['p50_ms'] is not None else '-'} | "
            f"{r['p95_ms'] if r['p95_ms'] is not None else '-'} | "
            f"{r['rss_mb'] if r['rss_mb'] is not None else '-'} |"
        )
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Benchmark YiIME cataloged language models")
    parser.add_argument("--catalog", type=Path, default=DEFAULT_CATALOG)
    parser.add_argument("--corpus", type=Path, default=None)
    parser.add_argument("--models-dir", type=Path, default=None)
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    parser.add_argument("--dry-run", action="store_true", help="Validate catalog & output schema without weights")
    args = parser.parse_args(argv)

    models = load_catalog(args.catalog)
    corpus = load_corpus(args.corpus)
    rows = evaluate_models(models, corpus, args.models_dir, args.dry_run)
    if args.json:
        print(json.dumps({"models": rows, "samples": len(corpus)}, ensure_ascii=False, indent=2))
    else:
        print(format_markdown(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
