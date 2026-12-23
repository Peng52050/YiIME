//! 附加词库：随包的领域词库与用户目录里导入、下载的 `.ym`、`.qj` 或 TSV。
//! 文件（`custom/dicts/` 与 `downloads/dicts/`，按 `[dictionaries] disabled` 过滤），加载后一起接到 Engine 上。
//! 通用大词库（[`GENERAL_DICTIONARY`]）不管在哪都标成补充词库（排序低主词库一档，见 `Dictionary::set_secondary`）；随包的那本缺省打开、列进 `disabled` 才关。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::DictionariesConfig;
use yiime_dictionary::{DictTier, Dictionary, GENERAL_DICTIONARY};

/// 按需下载的基础词组包文件名主干（约 30 万词，关闭 `[dictionaries] base` 时真正跳过 Mmap）。
pub const BASE_PHRASES_DICTIONARY: &str = "base-phrases";

/// 目录里能加载的扩展名，靠前的优先：同名的 `.yi` / `.ym` / `.qj` / `.tsv` 依次降级。
const EXTENSIONS: [&str; 4] = ["yi", "ym", "qj", "tsv"];

/// 可加载文件的快照：用于发现新增、移除与同名更新，不读取词库正文。
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    variants(dir)
        .into_iter()
        .filter_map(|(_, _, path)| {
            let metadata = std::fs::metadata(&path).ok()?;
            Some((path, metadata.modified().ok(), metadata.len()))
        })
        .collect()
}

/// 列出目录里的词库文件（按文件名排序，同名只留优先扩展名的那个），返回 (文件名不含扩展名, 路径)。目录不存在就是空。
/// 以 `.` 开头的隐藏文件跳过：macOS 打包 / 拷贝带出的 `._*` 元数据不是词库。
pub fn list(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut files = variants(dir);
    files.dedup_by(|a, b| a.0 == b.0);
    files
        .into_iter()
        .map(|(stem, _, path)| (stem, path))
        .collect()
}

fn variants(dir: &Path) -> Vec<(String, usize, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, usize, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let p = entry.path();
            let name = p.file_name()?.to_str()?;
            if name.starts_with('.') {
                return None;
            }
            let ty = entry.file_type().ok()?;
            if !(ty.is_file() || ty.is_symlink() && p.is_file()) {
                return None;
            }
            let extension = p.extension()?.to_str()?;
            let rank = EXTENSIONS.iter().position(|e| *e == extension)?;
            let stem = p.file_stem()?.to_str()?.to_owned();
            Some((stem, rank, p))
        })
        .collect();
    files.sort();
    files
}

/// 按词库文件名主干与来源目录判定五级词库角色：
/// - `general` → [`DictTier::General`]（低于方案/个人/基础，但严格高于分类词库）
/// - `base-phrases` → [`DictTier::Base`]
/// - `domain-*` / `idioms` 或来自随包 / 下载目录 → [`DictTier::Domain`]（永不标 `is_user` / `◈`）
/// - 其余用户个人导入目录 (`user/dicts/`) 文件 → [`DictTier::Personal`]
fn classify_extra_tier(stem: &str, from_bundled_or_download: bool) -> DictTier {
    if stem == GENERAL_DICTIONARY {
        DictTier::General
    } else if stem == BASE_PHRASES_DICTIONARY {
        DictTier::Base
    } else if stem.starts_with("domain-") || stem == "idioms" || from_bundled_or_download {
        DictTier::Domain
    } else {
        DictTier::Personal
    }
}

/// 待打开的词库：层级、序号、词库名与它的候选文件（文件名、大小、路径）。
type PendingDictionary = (DictTier, usize, String, Vec<(String, usize, PathBuf)>);

/// 加载没被关掉的词库：先收集随包目录与用户目录（`user_dirs[0]` 为个人导入目录，`user_dirs[1..]` 为下载目录），
/// 再按 [`DictTier`] 升序（`Personal → Base → General → Domain`）执行同名 `stem` 去重与打开，确保高层级覆盖低层级且扫描顺序与优先级一致。
/// `independent_main_dict = true` 仅屏蔽随包及用户目录中的 `general` 通用大词库；`base-phrases` 仅受 `config.base` 控制。
pub fn load(
    bundled_dir: Option<&Path>,
    user_dirs: &[&Path],
    config: &DictionariesConfig,
) -> Vec<Dictionary> {
    let mut pending: Vec<PendingDictionary> = Vec::new();
    let mut seq = 0usize;
    if let Some(dir) = bundled_dir {
        for candidates in variants(dir).chunk_by(|a, b| a.0 == b.0) {
            let stem = &candidates[0].0;
            if stem == BASE_PHRASES_DICTIONARY {
                if !config.base {
                    tracing::debug!(name = %stem, "base phrases disabled, mmap skipped");
                    continue;
                }
            } else if stem == GENERAL_DICTIONARY {
                if config.independent_main_dict {
                    tracing::debug!(name = %stem, "independent_main_dict on, bundled general dictionary skipped");
                    continue;
                }
                if !config.is_enabled(stem) {
                    continue;
                }
            } else if !config.is_domain_enabled(stem) {
                tracing::debug!(name = %stem, "bundled domain dictionary off, skipped");
                continue;
            }
            let tier = classify_extra_tier(stem, true);
            pending.push((tier, seq, stem.clone(), candidates.to_vec()));
            seq += 1;
        }
    }
    for (dir_idx, dir) in user_dirs.iter().enumerate() {
        let from_download = dir_idx >= 1;
        for candidates in variants(dir).chunk_by(|a, b| a.0 == b.0) {
            let stem = &candidates[0].0;
            if stem == BASE_PHRASES_DICTIONARY && !config.base {
                tracing::debug!(name = %stem, "base phrases disabled, user mmap skipped");
                continue;
            }
            if config.independent_main_dict && stem == GENERAL_DICTIONARY {
                tracing::debug!(name = %stem, "independent_main_dict on, general dictionary skipped");
                continue;
            }
            if !config.is_enabled(stem) {
                tracing::debug!(name = %stem, "extra dictionary disabled, skipped");
                continue;
            }
            let tier = classify_extra_tier(stem, from_download);
            pending.push((tier, seq, stem.clone(), candidates.to_vec()));
            seq += 1;
        }
    }
    // 先按层级升序（Personal → Base → General → Domain），同级保持原扫描顺序（随包优先于下载目录，再按文件名）。
    pending.sort_by_key(|(tier, order, _, _)| (*tier, *order));
    let mut loaded = Vec::new();
    let mut seen_stems: HashSet<String> = HashSet::new();
    for (tier, _, stem, candidates) in pending {
        if seen_stems.contains(stem.as_str()) {
            tracing::debug!(file = %candidates[0].2.display(), stem = %stem, "duplicate dictionary stem skipped");
            continue;
        }
        if let Some(dictionary) = open_first(&candidates, tier) {
            seen_stems.insert(stem);
            loaded.push(dictionary);
        }
    }
    loaded
}

fn open_first(candidates: &[(String, usize, PathBuf)], tier: DictTier) -> Option<Dictionary> {
    candidates
        .iter()
        .find_map(|(stem, rank, path)| open(stem, path, *rank < 2, tier))
}

fn open(stem: &str, path: &Path, packed: bool, tier: DictTier) -> Option<Dictionary> {
    let migrated;
    let load_path = if packed {
        migrated =
            yiime_format::upgrade_legacy_on_read(path, yiime_format::Kind::Dictionary, |p| {
                Dictionary::open_qj(p).map(|_| ())
            });
        migrated.as_path()
    } else {
        path
    };
    let result = if packed {
        Dictionary::open_qj(load_path)
    } else {
        Dictionary::from_path(load_path)
    };
    match result {
        Ok(mut dictionary) => {
            dictionary.set_tier(tier);
            tracing::info!(
                name = %dictionary.metadata().map_or(stem, |m| m.name.as_str()),
                file = %load_path.display(),
                entries = dictionary.len(),
                tier = ?tier,
                license = %dictionary.metadata().map_or("", |m| m.license.as_str()),
                "extra dictionary loaded"
            );
            Some(dictionary)
        }
        Err(error) => {
            tracing::warn!(file = %load_path.display(), %error, "extra dictionary could not be loaded");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    #[test]
    fn list_prefers_packed_over_tsv_with_same_stem() {
        let dir = std::env::temp_dir().join(format!("yima-extra-dicts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["idioms.qj", "idioms.tsv", "food.tsv", "notes.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }

        let listed = list(&dir);
        let names: Vec<(&str, &str)> = listed
            .iter()
            .map(|(stem, path)| (stem.as_str(), path.file_name().unwrap().to_str().unwrap()))
            .collect();
        assert_eq!(names, [("food", "food.tsv"), ("idioms", "idioms.qj")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_skips_hidden_files() {
        let dir = std::env::temp_dir().join(format!("yima-dot-dicts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["._idioms.qj", ".hidden.qj", "idioms.qj"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }

        let listed = list(&dir);
        let names: Vec<(&str, &str)> = listed
            .iter()
            .map(|(stem, path)| (stem.as_str(), path.file_name().unwrap().to_str().unwrap()))
            .collect();
        assert_eq!(names, [("idioms", "idioms.qj")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 通用大词库在用户目录里（设置里下载的）时也按补充词库排在主词库后面；别的用户词库照常。
    #[test]
    fn general_dictionary_in_user_dir_stays_secondary() {
        let dir = std::env::temp_dir().join(format!("yima-user-general-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{GENERAL_DICTIONARY}.tsv")),
            "按照规定\tan zhao gui ding\t10\n",
        )
        .unwrap();
        std::fs::write(dir.join("law.tsv"), "合同法\the tong fa\t10\n").unwrap();

        let loaded = load(None, &[dir.as_path()], &DictionariesConfig::default());
        let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
        // Personal（law）严格先于 General（general）加载
        assert_eq!(secondary, [false, true]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 随包和用户目录里都有通用大词库时只挂随包那本；随包的被关掉时用户那本也不挂（同一个开关）。
    #[test]
    fn bundled_general_dictionary_shadows_user_copy() {
        let root =
            std::env::temp_dir().join(format!("yima-bundled-general-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bundled, user) = (root.join("bundled"), root.join("user"));
        for dir in [&bundled, &user] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join(format!("{GENERAL_DICTIONARY}.tsv")),
                "按照规定\tan zhao gui ding\t10\n",
            )
            .unwrap();
        }
        std::fs::write(user.join("law.tsv"), "合同法\the tong fa\t10\n").unwrap();

        let loaded = load(
            Some(&bundled),
            &[user.as_path()],
            &DictionariesConfig::default(),
        );
        let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
        // Personal（law）严格先于 General（general）加载
        assert_eq!(secondary, [false, true]);

        let off = DictionariesConfig {
            disabled: vec![GENERAL_DICTIONARY.to_owned()],
            ..DictionariesConfig::default()
        };
        let loaded = load(Some(&bundled), &[user.as_path()], &off);
        let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
        assert_eq!(secondary, [false]);
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn corrupt_new_dictionary_cannot_shadow_good_legacy_or_tsv() {
        let dir = Scratch::new("extra-dict-variants");
        let legacy = dir.0.join("general.qj");
        let preferred = dir.0.join("general.yi");
        let tsv = dir.0.join("general.tsv");
        Dictionary::parse(
            "旧词	jiu ci	10
",
        )
        .unwrap()
        .write_qj(&legacy, &yiime_format::Metadata::default())
        .unwrap();
        let mut historical = std::fs::read(&legacy).unwrap();
        historical[..8].copy_from_slice(b"QINGJIAN");
        std::fs::write(&legacy, historical).unwrap();
        std::fs::write(
            &tsv,
            "后备	hou bei	10
",
        )
        .unwrap();
        // 看起来是合法 TSV 的坏二进制也不能越过真正的旧容器。
        std::fs::write(
            &preferred,
            "伪装	wei zhuang	10
",
        )
        .unwrap();
        let words = |syllables: &[&str]| {
            let dictionaries = load(None, &[&dir.0], &DictionariesConfig::default());
            assert_eq!(dictionaries.len(), 1);
            dictionaries[0]
                .lookup(syllables, false)
                .into_iter()
                .map(|m| m.text.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(words(&["jiu", "ci"]), ["旧词"]);
        assert!(words(&["wei", "zhuang"]).is_empty());
        assert_eq!(snapshot(&dir.0).len(), 3);
        std::fs::write(&legacy, b"QINGJIANbad").unwrap();
        assert_eq!(words(&["hou", "bei"]), ["后备"]);
        Dictionary::parse(
            "新词	xin ci	10
",
        )
        .unwrap()
        .write_qj(&preferred, &yiime_format::Metadata::default())
        .unwrap();
        assert_eq!(words(&["xin", "ci"]), ["新词"]);
        assert!(legacy.is_file() && tsv.is_file());
    }

    #[test]
    fn broken_bundled_general_keeps_usable_user_general() {
        let bundled = Scratch::new("extra-bundled-bad");
        let user = Scratch::new("extra-user-good");
        std::fs::write(bundled.0.join("general.yi"), b"broken").unwrap();
        std::fs::write(
            user.0.join("general.tsv"),
            "回退	hui tui	10
",
        )
        .unwrap();
        let dictionaries = load(Some(&bundled.0), &[&user.0], &DictionariesConfig::default());
        assert_eq!(dictionaries.len(), 1);
        assert!(dictionaries[0].is_secondary());
        assert_eq!(
            dictionaries[0].lookup(&["hui", "tui"], false)[0].text,
            "回退"
        );
    }

    #[test]
    fn independent_main_dict_skips_only_general_and_orders_by_tier() {
        let bundled = Scratch::new("extra-ind-bundled");
        let user = Scratch::new("extra-ind-user");
        let downloads = Scratch::new("extra-ind-dl");
        std::fs::write(bundled.0.join("general.tsv"), "大库\tda ku\t10\n").unwrap();
        std::fs::write(bundled.0.join("idioms.tsv"), "成语\tcheng yu\t10\n").unwrap();
        std::fs::write(downloads.0.join("general.tsv"), "下载大库\txia zai\t10\n").unwrap();
        std::fs::write(downloads.0.join("domain-law.tsv"), "法条\tfa tiao\t10\n").unwrap();
        std::fs::write(user.0.join("personal.tsv"), "个人\tge ren\t10\n").unwrap();
        // 同名 stem 放在个人目录与下载目录：Personal 必须覆盖 Domain
        std::fs::write(user.0.join("shared.tsv"), "个人覆盖\tge ren\t10\n").unwrap();
        std::fs::write(downloads.0.join("shared.tsv"), "下载被盖\tge ren\t999\n").unwrap();

        let cfg = DictionariesConfig {
            independent_main_dict: true,
            ..DictionariesConfig::default()
        };
        let loaded = load(
            Some(&bundled.0),
            &[user.0.as_path(), downloads.0.as_path()],
            &cfg,
        );
        let tiers: Vec<DictTier> = loaded.iter().map(Dictionary::tier).collect();
        assert_eq!(
            tiers,
            [
                DictTier::Personal,
                DictTier::Personal,
                DictTier::Domain,
                DictTier::Domain
            ]
        );
        let all_words: Vec<&str> = loaded
            .iter()
            .flat_map(|d| d.lookup(&["ge", "ren"], false).into_iter().map(|m| m.text))
            .collect();
        assert!(all_words.contains(&"个人覆盖"));
        assert!(!all_words.contains(&"下载被盖"));
    }

    #[test]
    fn classifies_general_above_domain_and_strips_user_flag_from_downloads() {
        let user = Scratch::new("extra-tier-user");
        let downloads = Scratch::new("extra-tier-downloads");
        std::fs::write(user.0.join("my-custom.tsv"), "自建\tzi jian\t10\n").unwrap();
        std::fs::write(user.0.join("domain-animals.tsv"), "熊猫\txiong mao\t10\n").unwrap();
        std::fs::write(downloads.0.join("general.tsv"), "通用\ttong yong\t10\n").unwrap();
        std::fs::write(downloads.0.join("law.tsv"), "法典\tfa dian\t10\n").unwrap();

        let loaded = load(
            None,
            &[user.0.as_path(), downloads.0.as_path()],
            &DictionariesConfig::default(),
        );
        let tier_of = |word: &str, syls: &[&str]| {
            loaded
                .iter()
                .find(|d| d.lookup(syls, false).iter().any(|m| m.text == word))
                .map(|d| (d.tier(), d.is_user(), d.is_secondary()))
                .unwrap()
        };
        assert_eq!(
            tier_of("自建", &["zi", "jian"]),
            (DictTier::Personal, true, false)
        );
        assert_eq!(
            tier_of("熊猫", &["xiong", "mao"]),
            (DictTier::Domain, false, true)
        );
        assert_eq!(
            tier_of("通用", &["tong", "yong"]),
            (DictTier::General, false, true)
        );
        assert_eq!(
            tier_of("法典", &["fa", "dian"]),
            (DictTier::Domain, false, true)
        );
        assert!(DictTier::Scheme < DictTier::Personal);
        assert!(DictTier::Personal < DictTier::Base);
        assert!(DictTier::Base < DictTier::General);
        assert!(DictTier::General < DictTier::Domain);
    }
}
