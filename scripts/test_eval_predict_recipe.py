import json
from pathlib import Path
import tempfile
import unittest

from eval_predict_recipe import (
    DEFAULT_RECIPE,
    load_predictions_jsonl,
    mix_corpus_counts,
    quadratic_position_weights,
    string_level_topk_metrics,
    token_loss_weight,
)


class EvalPredictRecipeTests(unittest.TestCase):
    def test_default_recipe_invariants(self):
        DEFAULT_RECIPE.validate()
        self.assertEqual(DEFAULT_RECIPE.vocab_size, 14_000)
        self.assertEqual(DEFAULT_RECIPE.last_pos_weight, 6.0)
        self.assertEqual(DEFAULT_RECIPE.punct_loss_weight, 0.1)
        self.assertAlmostEqual(DEFAULT_RECIPE.prose_ratio, 0.85)
        self.assertAlmostEqual(DEFAULT_RECIPE.spoken_ratio, 0.15)

    def test_quadratic_weights_and_punct_damping(self):
        weights = quadratic_position_weights(5, last_pos_weight=6.0)
        self.assertAlmostEqual(weights[0], 1.0)
        self.assertAlmostEqual(weights[-1], 6.0)
        self.assertAlmostEqual(weights[2], 2.25)
        self.assertTrue(all(a < b for a, b in zip(weights, weights[1:])))
        self.assertEqual(quadratic_position_weights(1, 6.0), [6.0])

        punct_w = token_loss_weight(4, 5, is_punct=True, last_pos_weight=6.0, punct_loss_weight=0.1)
        self.assertAlmostEqual(punct_w, 0.6)

    def test_corpus_mix_split_preserves_total(self):
        prose, spoken = mix_corpus_counts(10_001, 0.85, 0.15)
        self.assertEqual(prose + spoken, 10_001)
        self.assertEqual(prose, 8501)
        self.assertEqual(spoken, 1500)

    def test_string_level_topk_dedup_monotonicity_and_jsonl(self):
        preds = [
            ["你好", "你好", "世界", "朋友"],
            ["甲", "乙", "丙", "丁"],
            ["今天。", "明天", "后天"],
        ]
        golds = ["世界", "丁", "今天"]
        exact = string_level_topk_metrics(preds, golds, ks=(1, 3, 5))
        self.assertEqual(exact["top1"], 0.0)
        self.assertAlmostEqual(exact["top3"], round(1 / 3, 6))
        self.assertAlmostEqual(exact["top5"], round(2 / 3, 6))

        no_punct = string_level_topk_metrics(preds, golds, ks=(1, 3, 5), ignore_punct=True)
        self.assertAlmostEqual(no_punct["top1"], round(1 / 3, 6))
        self.assertLessEqual(no_punct["top1"], no_punct["top3"])
        self.assertLessEqual(no_punct["top3"], no_punct["top5"])

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "preds.jsonl"
            path.write_text(
                "\n".join(json.dumps({"target": g, "predictions": p}, ensure_ascii=False) for p, g in zip(preds, golds))
                + "\n",
                encoding="utf-8",
            )
            lp, lg = load_predictions_jsonl(path)
            self.assertEqual((lp, lg), (preds, golds))


if __name__ == "__main__":
    unittest.main()
