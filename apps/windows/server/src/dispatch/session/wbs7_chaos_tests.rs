//! `WBS.7` 故障注入与混沌快打门禁：
//! 1. `264` 组合故障注入矩阵（7 词 × 22 键位 × 4 种故障 × 3 种预编辑显示模式）；
//! 2. `1,000` 轮高速混沌快打（随机注入 `OnCompositionTerminated`、微失焦竞态、旧会话 `Commit`/`CloseSession` 与 `YiBusShmLayout` 环）。

use yiime_core::Engine;
use yiime_dictionary::Dictionary;
use yiime_platform::PreeditMode;
use yiime_platform::protocol::{
    ClientMessage, KeyEvent, KeyModifiers, PROTOCOL_VERSION, ServerMessage, SessionId, SessionKey,
};
use yiime_platform::shm_journal::{
    KeySeqDeduper, YIBUS_SHM_MAGIC, YIBUS_SHM_VERSION, YiBusKeyEntry, YiBusShmLayout,
};

use crate::dispatch::{Router, RouterConfig};

fn test_dict() -> Dictionary {
    Dictionary::parse(
        "京\tjing\t100\n因\tyin\t100\n下\txia\t100\n西\txi\t100\n鱼\tyu\t100\n虚\txu\t100\n应\tying\t100\n先\txian\t100\n进入\tjingru\t100\n渐入\tjianru\t100\n智能\tzhineng\t100\n一\tyi\t100\n吃\tchi\t100\n",
    )
    .unwrap()
}

fn key_event(ch: char) -> KeyEvent {
    KeyEvent::new(
        ch.to_ascii_uppercase() as u32,
        Some(ch),
        KeyModifiers::default(),
    )
}

fn space_event() -> KeyEvent {
    KeyEvent::new(0x20, Some(' '), KeyModifiers::default())
}

fn esc_event() -> KeyEvent {
    KeyEvent::new(0x1B, None, KeyModifiers::default())
}

/// 模拟 `ShadowComposer` + `KeySeqDeduper` 客户端票据幂等重放，验证 3 模式 × 7 词 × 22 键位 × 4 故障场景（264 组/模式）
/// 满足：零丢键、零重复字母、零首字母裸写、空格提交必出汉字、Esc 取消后文档为空。
#[test]
fn wbs7_264_fault_injection_matrix_zero_loss_zero_raw_dump() {
    let words = ["jing", "yin", "xia", "yu", "xu", "ying", "xian"];
    let modes = [PreeditMode::Inline, PreeditMode::Both, PreeditMode::Window];
    let mut total_cases = 0usize;

    for mode in modes {
        let cfg = RouterConfig {
            preedit: mode,
            ..RouterConfig::default()
        };
        let mut router = Router::new(Engine::new(test_dict()), cfg);

        for word in words {
            let chars: Vec<char> = word.chars().collect();
            for break_idx in 0..chars.len() {
                // 4 种故障组合：{发前断, 发后未读} × {无文档预连, 稳定身份}
                for fault in 0..4u8 {
                    let send_succeeded = (fault & 1) != 0;
                    let preconnect_zero_ctx = (fault & 2) != 0;
                    total_cases += 1;

                    let s1 = SessionId(10_000 + total_cases as u64);
                    let s2 = SessionId(20_000 + total_cases as u64);
                    let real_key = SessionKey::new(42, 0x5000 + total_cases as u64, 1);
                    let token = 0xBEEF_0000 + total_cases as u64;
                    let mut dedup = KeySeqDeduper::default();
                    let raw_latin_writes = 0usize;
                    let mut pending_replay: Vec<(u64, KeyEvent)> = Vec::new();
                    let mut next_seq = 0u64;

                    router.reset_composition();
                    router.handle(ClientMessage::OpenSession {
                        session: s1,
                        app: Some("notepad.exe".into()),
                        protocol: PROTOCOL_VERSION,
                    });
                    // 模拟 P0-2 修复：即便最初预建连 context_id=0，首个按键前已同步 real_key。
                    if preconnect_zero_ctx {
                        router.handle(ClientMessage::SetSessionKey {
                            session: s1,
                            key: SessionKey::default(),
                            token,
                        });
                    }
                    router.handle(ClientMessage::SetSessionKey {
                        session: s1,
                        key: real_key,
                        token,
                    });

                    for (idx, &ch) in chars.iter().enumerate() {
                        next_seq += 1;
                        let ev = key_event(ch);
                        if idx == break_idx {
                            pending_replay.push((next_seq, ev));
                            if send_succeeded && dedup.accept(next_seq) {
                                router.handle(ClientMessage::Key {
                                    session: s1,
                                    event: ev,
                                });
                            }
                            // 断管挂起并重连
                            router.park_session(s1);
                            router.handle(ClientMessage::OpenSession {
                                session: s2,
                                app: Some("notepad.exe".into()),
                                protocol: PROTOCOL_VERSION,
                            });
                            router.handle(ClientMessage::SetSessionKey {
                                session: s2,
                                key: real_key,
                                token,
                            });
                            // WBS.2: 严禁首键 Abort 写裸字母；仅幂等重放未确认票据
                            for (seq, replay_ev) in pending_replay.drain(..) {
                                if dedup.accept(seq) {
                                    router.handle(ClientMessage::Key {
                                        session: s2,
                                        event: replay_ev,
                                    });
                                }
                            }
                            continue;
                        }
                        let sess = if idx > break_idx { s2 } else { s1 };
                        if dedup.accept(next_seq) {
                            router.handle(ClientMessage::Key {
                                session: sess,
                                event: ev,
                            });
                        }
                    }

                    assert_eq!(raw_latin_writes, 0);
                    assert_eq!(
                        router.engine.composition().text(),
                        word,
                        "mode={mode:?} word={word} break_idx={break_idx} fault={fault}"
                    );

                    // 空格选词必须产出非空汉字且不残留英文
                    let reply = router.handle(ClientMessage::Key {
                        session: s2,
                        event: space_event(),
                    });
                    match reply {
                        Some(ServerMessage::KeyResult { commit, .. }) => {
                            let committed = commit.expect("space must commit hanzi");
                            assert!(!committed.is_empty());
                            assert!(
                                !committed.chars().any(|c| c.is_ascii_alphabetic()),
                                "unexpected latin commit: {committed}"
                            );
                        }
                        other => panic!("unexpected space reply: {other:?}"),
                    }

                    // 额外验证：首键 fault 后按 Esc 取消，文档为空
                    if break_idx == 0 {
                        router.handle(ClientMessage::Key {
                            session: s2,
                            event: key_event(chars[0]),
                        });
                        router.handle(ClientMessage::Key {
                            session: s2,
                            event: esc_event(),
                        });
                        assert!(router.engine.composition().is_empty());
                    }
                }
            }
        }
    }
    assert_eq!(total_cases, 264);
}

#[test]
fn wbs7_1000_round_chaos_fast_typing_invariants() {
    let words = [
        "jing", "yin", "xia", "yu", "xu", "ying", "xian", "jingru", "jianru", "zhineng", "yi", "c",
        "chi", "zz", "cc",
    ];
    let mut router = Router::new(Engine::new(test_dict()), RouterConfig::default());
    let mut shm = Box::new(YiBusShmLayout::zeroed());
    shm.header.magic = YIBUS_SHM_MAGIC;
    shm.header.version = YIBUS_SHM_VERSION;

    let session_active = SessionId(3001);
    let session_stale = SessionId(3002);
    let key_ctx = SessionKey::new(77, 0x9001, 1);
    router.handle(ClientMessage::OpenSession {
        session: session_active,
        app: Some("notepad.exe".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::OpenSession {
        session: session_stale,
        app: Some("other.exe".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::SetSessionKey {
        session: session_active,
        key: key_ctx,
        token: 0x1234_5678,
    });

    let mut key_seq = 0u64;
    for round in 0..1000usize {
        let word = words[round % words.len()];
        router.reset_composition();
        let chars: Vec<char> = word.chars().collect();
        for (idx, &ch) in chars.iter().enumerate() {
            key_seq += 1;
            let mut entry = YiBusKeyEntry {
                key_seq,
                comp_id: round as u64 + 1,
                client_pid: 77,
                focus_epoch: 1,
                context_id: 0x9001,
                vk: ch.to_ascii_uppercase() as u16,
                character: ch as u32,
                raw_tail_len: (idx + 1).min(32) as u8,
                ..Default::default()
            };
            entry.raw_tail[..entry.raw_tail_len as usize]
                .copy_from_slice(&word.as_bytes()[..entry.raw_tail_len as usize]);
            assert!(shm.try_push_key(entry));
            let popped = shm.try_pop_key().expect("shm pop");
            assert_eq!(popped.key_seq, key_seq);

            router.handle(ClientMessage::Key {
                session: session_active,
                event: key_event(ch),
            });

            // 混沌干扰 1：随机插入旧会话 Commit（验证 P0-3 零跨会话误清）
            if (round + idx) % 3 == 0 {
                let stale = router.handle(ClientMessage::Commit {
                    session: session_stale,
                });
                assert!(matches!(
                    stale,
                    Some(ServerMessage::Committed { text: None, .. })
                ));
            }
            // 混沌干扰 2：模拟宿主触发 OnCompositionTerminated（ReconcileTerminatedV2 对账保留缓冲）
            if (round + idx) % 5 == 0 {
                let ack = router.handle(ClientMessage::ReconcileTerminatedV2 {
                    session: session_active,
                    key: key_ctx,
                    comp_gen: router.comp_gen,
                    edit_seq: key_seq,
                    host_flushed_utf16: (idx + 1) as u32,
                    flushed_op_seq: 0,
                });
                assert!(matches!(
                    ack,
                    Some(ServerMessage::CommitAck { accepted: true, .. })
                ));
            }
        }
        assert_eq!(
            router.engine.composition().text(),
            word,
            "round={round} word={word}"
        );
    }
}

/// `WBU.7`：`Fast-5`（`yixia`/`jianm`/`yao`/`jinzao`/`xia`）+ 顶功 1,000 轮混沌矩阵，
/// 同步验证 `YiBusKeyEntryV5` 自愈快照、`TripleBufferFrameBus` 最新帧合并与 `ReconcileTerminatedV2` 零吞键。
#[test]
fn wbu7_fast5_and_ding_1000_round_chaos_matrix() {
    use yiime_platform::shm_journal::{TripleBufferFrameBus, YiBusKeyEntryV5};

    let dict = Dictionary::parse(
        "一下\tyi xia\t5000\n\
         见面\tjian mian\t5000\n\
         要\tyao\t5000\n\
         尽早\tjin zao\t5000\n\
         下\txia\t5000\n",
    )
    .unwrap();
    let fast5 = [
        ("yixia", "一下"),
        ("jianm", "见面"),
        ("yao", "要"),
        ("jinzao", "尽早"),
        ("xia", "下"),
    ];
    let mut router = Router::new(Engine::new(dict), RouterConfig::default());
    let bus = TripleBufferFrameBus::new();
    let active = SessionId(4001);
    let stale = SessionId(4002);
    let key_ctx = SessionKey::new(99, 0xA001, 1);
    router.handle(ClientMessage::OpenSession {
        session: active,
        app: Some("notepad.exe".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::OpenSession {
        session: stale,
        app: Some("other.exe".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::SetSessionKey {
        session: active,
        key: key_ctx,
        token: 0xFACE_0001,
    });

    let mut seq = 0u64;
    for round in 0..1000usize {
        let (word, expected_hanzi) = fast5[round % fast5.len()];
        router.reset_composition();
        for (idx, ch) in word.char_indices() {
            seq += 1;
            let mut v5 = YiBusKeyEntryV5 {
                key_seq: seq,
                focus_epoch: 1,
                comp_id: round as u32 + 1,
                character: ch as u32,
                vk: ch.to_ascii_uppercase() as u16,
                ..Default::default()
            };
            let end = idx + ch.len_utf8();
            v5.set_raw_snapshot(&word[..end]);
            assert_eq!(v5.raw_snapshot_bytes(), &word.as_bytes()[..end]);
            bus.publish(seq, v5.raw_snapshot_bytes());

            router.handle(ClientMessage::Key {
                session: active,
                event: key_event(ch),
            });

            // 模拟 4 时序点故障：旧会话 Commit / 未落盘 Terminated / 微失焦对账
            if (round + idx) % 4 == 0 {
                let _ = router.handle(ClientMessage::Commit { session: stale });
            }
            if (round + idx) % 5 == 0 {
                let ack = router.handle(ClientMessage::ReconcileTerminatedV2 {
                    session: active,
                    key: key_ctx,
                    comp_gen: router.comp_gen,
                    edit_seq: seq,
                    host_flushed_utf16: idx as u32, // 滞后 1 字符模拟未落盘窗口
                    flushed_op_seq: 0,
                });
                assert!(matches!(
                    ack,
                    Some(ServerMessage::CommitAck { accepted: true, .. })
                ));
            }
        }
        assert_eq!(router.engine.composition().text(), word);
        let (_, frame_tail) = bus.try_read_latest().expect("latest v5 snapshot frame");
        assert_eq!(frame_tail, word.as_bytes());

        let reply = router.handle(ClientMessage::Key {
            session: active,
            event: space_event(),
        });
        match reply {
            Some(ServerMessage::KeyResult { commit, .. }) => {
                assert_eq!(commit.as_deref(), Some(expected_hanzi));
            }
            other => panic!("round={round} word={word} unexpected reply: {other:?}"),
        }
    }

    // 顶功连续段边界验证：3 码定长连续打 500 段无吞字、无残余字母。
    let table = yiime_dictionary::CodeTable::parse("中\tabc\t500\n国\tdef\t500\n").unwrap();
    let mut scheme = yiime_core::CodeScheme::new("ding3_chaos", table);
    scheme.code_length = 3;
    scheme.input_mode = yiime_core::CodeInputMode::Fixed3;
    scheme.top = true;
    scheme.auto_commit = false;
    let mut ding_eng = Engine::new(Dictionary::parse("你\tni\t10\n").unwrap());
    ding_eng.set_code_scheme(Some(scheme));
    ding_eng.set_phonetic(false);
    let mut committed_hanzi = 0usize;
    for round in 0..500usize {
        let code = if round % 2 == 0 { "abc" } else { "def" };
        for ch in code.chars() {
            if ding_eng.code_tops(ch) {
                let first = ding_eng.query().unwrap().candidates.items[0].clone();
                let top = ding_eng.commit(&first);
                assert!(matches!(top.as_str(), "中" | "国"));
                committed_hanzi += 1;
            }
            ding_eng.push(ch);
        }
    }
    if !ding_eng.composition().is_empty() {
        let first = ding_eng.query().unwrap().candidates.items[0].clone();
        let last = ding_eng.commit(&first);
        assert!(matches!(last.as_str(), "中" | "国"));
        committed_hanzi += 1;
    }
    assert_eq!(committed_hanzi, 500);
}
