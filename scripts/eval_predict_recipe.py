#!/usr/bin/env python3
"""Clean-room predictive-text training recipe spec and string-level Top-K evaluator skeleton.

Recipe & math ONLY — zero weights, vocabularies, or corpora from CC BY-NC-SA sources.
Full model training requires external permissively-licensed corpora and GPU compute.

Usage:
  python scripts/eval_predict_recipe.py --dry-run
  python scripts/eval_predict_recipe.py --predictions preds.jsonl [--ks 1,3,5] [--ignore-punct]
"""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import json
from pathlib import Path
import sys
import unicodedata
from typing import Iterable, Sequence


SPECIAL_TOKENS = ("<pad>", "<unk>", "<bos>", "<eos>")


@dataclass(frozen=True)
class TrainingRecipe:
    vocab_size: int = 14_000
    last_pos_weight: float = 6.0
    punct_loss_weight: float = 0.1
    prose_ratio: float = 0.85
    spoken_ratio: float = 0.15
    special_tokens: tuple[str, ...] = SPECIAL_TOKENS

    def validate(self) -> None:
        if self.vocab_size <= len(self.special_tokens):
            raise ValueError("vocab_size must exceed special token count")
        if self.last_pos_weight < 1.0:
            raise ValueError("last_pos_weight must be >= 1.0")
        if not (0.0 < self.punct_loss_weight <= 1.0):
            raise ValueError("punct_loss_weight must be in (0, 1]")
        if abs((self.prose_ratio + self.spoken_ratio) - 1.0) > 1e-6:
            raise ValueError("prose_ratio + spoken_ratio must equal 1.0")
        if self.prose_ratio < 0.0 or self.spoken_ratio < 0.0:
            raise ValueError("mixture ratios must be non-negative")


DEFAULT_RECIPE = TrainingRecipe()


def quadratic_position_weights(seq_len: int, last_pos_weight: float = 6.0) -> list[float]:
    """Return quadratic position weights ramping from 1.0 (index 0) to last_pos_weight (index L-1)."""
    if seq_len <= 0:
        raise ValueError("seq_len must be > 0")
    if last_pos_weight < 1.0:
        raise ValueError("last_pos_weight must be >= 1.0")
    if seq_len == 1:
        return [float(last_pos_weight)]
    span = float(last_pos_weight - 1.0)
    denom = float(seq_len - 1)
    return [1.0 + span * ((i / denom) ** 2) for i in range(seq_len)]


def token_loss_weight(
    pos: int,
    seq_len: int,
    is_punct: bool,
    last_pos_weight: float = 6.0,
    punct_loss_weight: float = 0.1,
) -> float:
    """Compute final per-position loss weight combining quadratic tail ramp and punctuation damping."""
    if not (0 <= pos < seq_len):
        raise ValueError("pos must satisfy 0 <= pos < seq_len")
    if not (0.0 < punct_loss_weight <= 1.0):
        raise ValueError("punct_loss_weight must be in (0, 1]")
    pos_w = quadratic_position_weights(seq_len, last_pos_weight)[pos]
    return pos_w * (punct_loss_weight if is_punct else 1.0)


def mix_corpus_counts(
    total_samples: int,
    prose_ratio: float = 0.85,
    spoken_ratio: float = 0.15,
) -> tuple[int, int]:
    """Split a target sample budget into (prose_count, spoken_count)."""
    if total_samples < 0:
        raise ValueError("total_samples must be >= 0")
    if abs((prose_ratio + spoken_ratio) - 1.0) > 1e-6:
        raise ValueError("prose_ratio + spoken_ratio must equal 1.0")
    prose = round(total_samples * prose_ratio)
    spoken = total_samples - prose
    return prose, spoken


def normalize_text(text: str, ignore_punct: bool = False) -> str:
    stripped = text.strip()
    if not ignore_punct:
        return stripped
    return "".join(ch for ch in stripped if not unicodedata.category(ch).startswith("P"))


def string_level_topk_metrics(
    predictions: Sequence[Sequence[str]],
    gold_targets: Sequence[str],
    ks: Iterable[int] = (1, 3, 5),
    ignore_punct: bool = False,
) -> dict[str, float]:
    """Compute vocabulary-agnostic string-level Top-K hit rates."""
    if len(predictions) != len(gold_targets):
        raise ValueError("predictions and gold_targets must have identical length")
    if not gold_targets:
        raise ValueError("gold_targets cannot be empty")
    sorted_ks = sorted(set(int(k) for k in ks))
    if not sorted_ks or sorted_ks[0] <= 0:
        raise ValueError("ks must contain positive integers")

    hits = {k: 0 for k in sorted_ks}
    total = len(gold_targets)
    for cands, gold in zip(predictions, gold_targets):
        norm_gold = normalize_text(gold, ignore_punct=ignore_punct)
        dedup: list[str] = []
        seen: set[str] = set()
        for cand in cands:
            nc = normalize_text(cand, ignore_punct=ignore_punct)
            if nc and nc not in seen:
                seen.add(nc)
                dedup.append(nc)
        for k in sorted_ks:
            if norm_gold in dedup[:k]:
                hits[k] += 1
    return {f"top{k}": round(hits[k] / total, 6) for k in sorted_ks}


def load_predictions_jsonl(path: Path) -> tuple[list[list[str]], list[str]]:
    preds: list[list[str]] = []
    golds: list[str] = []
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line:
            continue
        row = json.loads(line)
        preds.append([str(x) for x in row["predictions"]])
        golds.append(str(row["target"]))
    return preds, golds


def synthetic_fixture() -> tuple[list[list[str]], list[str]]:
    """Tiny synthetic smoke-test fixture (not a benchmark or corpus)."""
    preds = [
        ["世界", "你好", "朋友", "时间", "工作"],
        ["天气", "事情", "地方", "心情", "新闻"],
        ["方法", "工具", "输入", "系统", "模型"],
        ["问题", "方案", "计划", "测试", "结果"],
    ]
    golds = ["世界", "心情", "输入法", "计划"]
    return preds, golds


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true", help="Run synthetic smoke check")
    parser.add_argument("--predictions", type=Path, default=None, help="JSONL with {target, predictions}")
    parser.add_argument("--ks", default="1,3,5", help="Comma-separated K values")
    parser.add_argument("--ignore-punct", action="store_true")
    args = parser.parse_args(argv)

    DEFAULT_RECIPE.validate()
    ks = [int(x.strip()) for x in args.ks.split(",") if x.strip()]
    if args.dry_run or args.predictions is None:
        preds, golds = synthetic_fixture()
        mode = "dry-run-synthetic"
    else:
        preds, golds = load_predictions_jsonl(args.predictions)
        mode = "predictions-jsonl"

    metrics = string_level_topk_metrics(preds, golds, ks=ks, ignore_punct=args.ignore_punct)
    prose_n, spoken_n = mix_corpus_counts(100_000, DEFAULT_RECIPE.prose_ratio, DEFAULT_RECIPE.spoken_ratio)
    report = {
        "mode": mode,
        "recipe": asdict(DEFAULT_RECIPE),
        "example_100k_split": {"prose": prose_n, "spoken": spoken_n},
        "samples": len(golds),
        "metrics": metrics,
        "note": "Skeleton only: full model weight training requires external compliant corpus and GPU.",
    }
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
