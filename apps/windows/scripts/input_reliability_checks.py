#!/usr/bin/env python3
"""Contract checks and fault-injection protocol simulation for Wave BK input reliability invariants."""

import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[3]


class InputReliabilityFaultSimulator:
    """Models YiIPC v2 TSF/Server state machine for end-to-end fault injection (WBK.8 / M-09)."""

    GRACE_MS = 120

    def __init__(self):
        self.focus_state = "Focused"
        self.blur_at_ms = None
        self.client_pid = 4242
        self.context_id = 0x1001
        self.focus_epoch = 1
        self.comp_gen = 1
        self.edit_seq = 0
        self.edit_seq_floor = 0
        self.server_buf = ""
        self.flushed_inline = ""
        self.committed = []
        self.seen_commit_ids = set()
        self.parked = None  # (session_key, buf)
        self.connected = True
        self.pending_async_edits = []  # (edit_seq, focus_epoch, preedit_text)

    @property
    def session_key(self):
        return (self.client_pid, self.context_id, self.focus_epoch)

    def type_char(self, ch, now_ms=0, timeout=False):
        if self.focus_state == "GraceParked":
            if self.blur_at_ms is not None and now_ms - self.blur_at_ms < self.GRACE_MS:
                self.focus_state = "Focused"
                self.blur_at_ms = None
            else:
                self.flush_expired_grace(now_ms)
        if timeout or not self.connected:
            # WBK.3: NEVER dump raw preedit + c into committed on timeout while composing.
            if self.server_buf or self.flushed_inline:
                return False
            return True
        self.server_buf += ch
        self.edit_seq += 1
        # Schedule async DoEditSession update
        self.pending_async_edits.append((self.edit_seq, self.focus_epoch, self.server_buf))
        return True

    def inject_terminated(self, comp_gen=None):
        """Inject host OnCompositionTerminated + YiIPC v2 ReconcileTerminatedV2."""
        target_gen = self.comp_gen if comp_gen is None else comp_gen
        if target_gen != self.comp_gen:
            return
        # WBK.4: atomic clear of preedit/flushed_inline + bump focus_epoch & edit_seq_floor
        self.flushed_inline = ""
        self.focus_epoch += 1
        self.edit_seq_floor = self.edit_seq
        # WBK.2: ReconcileTerminatedV2 with flushed_op_seq=0 preserves server buffer for continuation
        self.comp_gen += 1

    def flush_async_edit_out_of_order(self, reverse=True):
        edits = list(reversed(self.pending_async_edits)) if reverse else list(self.pending_async_edits)
        self.pending_async_edits.clear()
        for seq, epoch, preedit in edits:
            # WBK.4: edit_seq fence drops stale DoEditSession edits
            if seq <= self.edit_seq_floor or epoch != self.focus_epoch:
                continue
            self.flushed_inline = preedit

    def inject_micro_blur(self, now_ms, duration_ms):
        self.focus_state = "GraceParked"
        self.blur_at_ms = now_ms
        return self.expire_or_regain(now_ms + duration_ms)

    def expire_or_regain(self, now_ms):
        if self.focus_state == "GraceParked" and now_ms - self.blur_at_ms >= self.GRACE_MS:
            self.flush_expired_grace(now_ms)
            return "Terminated"
        self.focus_state = "Focused"
        self.blur_at_ms = None
        return "Focused"

    def flush_expired_grace(self, now_ms):
        if self.server_buf:
            self.commit(self.server_buf, commit_id=(self.focus_epoch << 32) | self.edit_seq)
            self.server_buf = ""
        self.flushed_inline = ""
        self.focus_state = "Terminated"
        self.blur_at_ms = None

    def inject_disconnect_and_reconnect(self, same_context=True):
        self.parked = (self.session_key, self.server_buf)
        self.connected = False
        self.server_buf = ""
        # Attempt reconnect
        self.connected = True
        incoming_key = self.session_key if same_context else (self.client_pid, self.context_id + 1, self.focus_epoch)
        if self.parked and self.parked[0] == incoming_key:
            self.server_buf = self.parked[1]
            self.parked = None
            return True
        return False

    def commit(self, text, commit_id):
        if commit_id in self.seen_commit_ids:
            return False
        self.seen_commit_ids.add(commit_id)
        self.committed.append(text)
        return True


class InputReliabilityContractTests(unittest.TestCase):
    def test_wbd1_resume_token_and_isolated_parked_sessions(self):
        msg = (ROOT / "apps/windows/server/src/dispatch/message.rs").read_text("utf-8")
        session = (ROOT / "apps/windows/server/src/dispatch/session/mod.rs").read_text("utf-8")
        self.assertIn("SetSessionKey", msg)
        self.assertNotIn("self.parked_focus.take()", msg)
        self.assertIn("MAX_PARKED_SESSIONS", session)
        self.assertIn("matches_same_context", session)

    def test_wbd2_commit_journal_and_ack(self):
        client = (ROOT / "crates/yiime-ipc/src/protocol/client.rs").read_text("utf-8")
        dispatch = (ROOT / "apps/windows/server/src/dispatch/mod.rs").read_text("utf-8")
        commit_ledger = (ROOT / "apps/windows/server/src/dispatch/session/commit_ledger.rs").read_text("utf-8")
        self.assertIn("CommitAckV2", client)
        self.assertIn("ReconcileTerminatedV2", client)
        self.assertIn("commit_journal", dispatch)
        self.assertIn("ack_commit_id", commit_ledger)

    def test_wbk2_wbk3_wbk4_contracts_and_no_raw_abort_dump(self):
        sink = (ROOT / "apps/windows/tsf/src/com/composition/sink.rs").read_text("utf-8")
        update = (ROOT / "apps/windows/tsf/src/com/edit/update.rs").read_text("utf-8")
        key_sink = (ROOT / "apps/windows/tsf/src/com/service/key_sink/mod.rs").read_text("utf-8")
        key_sink_reconcile = (ROOT / "apps/windows/tsf/src/com/service/key_sink/reconcile.rs").read_text("utf-8")
        poll = (ROOT / "apps/windows/tsf/src/com/poll/mod.rs").read_text("utf-8")
        self.assertIn("terminated_if_current", sink)
        self.assertIn("is_edit_seq_fresh", update)
        self.assertIn("reconcile_terminated_v2", key_sink + key_sink_reconcile)
        self.assertNotIn("self.shared.preedit()", poll)
        self.assertNotIn("let mut text = self.shared.preedit();", key_sink)

    def test_wbd4_hook_and_shift_pending_safety(self):
        hook = (ROOT / "apps/windows/server/src/hook.rs").read_text("utf-8")
        hook_reconcile = (ROOT / "apps/windows/server/src/hook/reconcile.rs").read_text("utf-8")
        self.assertIn("LAST_FOCUS_HWND", hook_reconcile)
        self.assertIn("should_invalidate_object_focus", hook_reconcile)
        self.assertNotIn(
            "// Router 若已经开始处理旧键，放行本次按键后作废整段旧组句。\n        self.retire();",
            hook,
        )

    def test_wbd5_anonymous_trace_fields_present(self):
        trace = (ROOT / "apps/windows/server/src/dispatch/trace.rs").read_text("utf-8")
        for field in ("pre_len", "post_len", "cand_count", "commit_len", "reset_reason"):
            self.assertIn(field, trace)


class FaultInjectionReliabilityTests(unittest.TestCase):
    def test_1000_jian_ying_with_all_five_fault_classes_zero_premature_or_duplicate_commit(self):
        words = ["jian", "ying"]
        total = 0
        for i in range(500):
            for word in words:
                total += 1
                sim = InputReliabilityFaultSimulator()
                t = 0
                for pos, ch in enumerate(word):
                    t += 20
                    sim.type_char(ch, now_ms=t)
                    fault = (i + pos) % 5
                    if pos == 1 and fault == 0:
                        # Fault 1: Host OnCompositionTerminated mid-word
                        sim.inject_terminated()
                    elif pos == 1 and fault == 1:
                        # Fault 2: Transient 80ms pipe timeout during typing
                        self.assertFalse(sim.type_char(ch, now_ms=t + 1, timeout=True))
                    elif pos == 2 and fault == 2:
                        # Fault 3: Out-of-order delayed DoEditSession after Terminated
                        sim.inject_terminated()
                        sim.flush_async_edit_out_of_order(reverse=True)
                        self.assertEqual(sim.flushed_inline, "")
                    elif pos == 2 and fault == 3:
                        # Fault 4: Micro-blur (<120ms) preserves composition
                        self.assertEqual(sim.inject_micro_blur(t, duration_ms=80), "Focused")
                    elif pos == 1 and fault == 4:
                        # Fault 5: Disconnect & reconnect rejects foreign context, resumes exact SessionKey
                        self.assertFalse(sim.inject_disconnect_and_reconnect(same_context=False))
                        self.assertTrue(sim.inject_disconnect_and_reconnect(same_context=True))

                    # Hard invariant: zero premature commits mid-word
                    self.assertEqual(sim.committed, [], f"premature commit on {word} iter={i}")

                # Explicit final commit must succeed once and ignore duplicate commit_id
                cid = (sim.focus_epoch << 32) | (total * 10)
                self.assertTrue(sim.commit(word, cid))
                self.assertFalse(sim.commit(word, cid))
                self.assertEqual(sim.committed, [word])

        self.assertEqual(total, 1000)

    def test_real_blur_past_120ms_commits_once(self):
        sim = InputReliabilityFaultSimulator()
        sim.type_char("j", now_ms=0)
        sim.type_char("i", now_ms=20)
        self.assertEqual(sim.inject_micro_blur(20, duration_ms=120), "Terminated")
        self.assertEqual(sim.committed, ["ji"])


if __name__ == "__main__":
    unittest.main()
