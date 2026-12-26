#!/usr/bin/env python3
"""Static contract checks for Wave BD/BI input reliability invariants (WBD.1-WBD.5, WBI.1-WBI.4)."""

import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[3]


class InputReliabilityContractTests(unittest.TestCase):
    def test_wbd1_resume_token_and_isolated_parked_sessions(self):
        msg = (ROOT / "apps/windows/server/src/dispatch/message.rs").read_text("utf-8")
        session = (ROOT / "apps/windows/server/src/dispatch/session/mod.rs").read_text("utf-8")
        self.assertIn("SetResumeToken", msg)
        self.assertNotIn("self.parked_focus.take()", msg)
        self.assertIn("MAX_PARKED_SESSIONS", session)
        self.assertIn("resume_token == token", session)

    def test_wbd2_commit_journal_and_ack(self):
        client = (ROOT / "crates/yiime-ipc/src/protocol/client.rs").read_text("utf-8")
        dispatch = (ROOT / "apps/windows/server/src/dispatch/mod.rs").read_text("utf-8")
        self.assertIn("CommitAck", client)
        self.assertIn("ReconcileTerminated", client)
        self.assertIn("commit_journal", dispatch)
        self.assertIn("ack_commit_seq", dispatch)

    def test_wbd3_comp_gen_sink_and_focus_loss_commit_safety(self):
        sink = (ROOT / "apps/windows/tsf/src/com/composition/sink.rs").read_text("utf-8")
        update = (ROOT / "apps/windows/tsf/src/com/edit/update.rs").read_text("utf-8")
        key_sink = (ROOT / "apps/windows/tsf/src/com/service/key_sink/mod.rs").read_text("utf-8")
        self.assertIn("terminated_if_current", sink)
        # WBI.3 用两级准入（commit_only_fallback + apply_commit_only）取代旧 allow_focus_loss_commit，
        # 保证非空 commit 跨子焦点微抖动必达写入
        self.assertIn("commit_only_fallback", update)
        self.assertIn("apply_commit_only", update)
        self.assertIn("stale_unflushed", key_sink)

    def test_wbd4_hook_and_shift_pending_safety(self):
        hook = (ROOT / "apps/windows/server/src/hook.rs").read_text("utf-8")
        self.assertIn("LAST_FOCUS_HWND", hook)
        self.assertNotIn(
            "// Router 若已经开始处理旧键，放行本次按键后作废整段旧组句。\n        self.retire();",
            hook,
        )

    def test_wbd5_anonymous_trace_fields_present(self):
        trace = (ROOT / "apps/windows/server/src/dispatch/trace.rs").read_text("utf-8")
        for field in ("pre_len", "post_len", "cand_count", "commit_len", "reset_reason"):
            self.assertIn(field, trace)


if __name__ == "__main__":
    unittest.main()
