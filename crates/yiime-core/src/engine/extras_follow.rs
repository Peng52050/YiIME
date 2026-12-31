use super::{Candidate, CandidateKind, EMOJI_SCAN, EmojiTable};

/// 给前 [`EMOJI_SCAN`] 个词配 `table` 里的条目，插在词（以及紧挨着它的英文词、已经配上的条目）后面。
/// 词后面紧挨着的英文词候选（中文优先时 `key` → 可以、key）不被挤开，配的条目排在它之后。
pub(super) fn insert_following(
    items: &mut Vec<Candidate>,
    table: &EmojiTable,
    kind: CandidateKind,
    per_word: usize,
    limit: usize,
) {
    let mut inserted = 0;
    let mut index = 0;
    let mut scanned = 0;
    while index < items.len() && scanned < EMOJI_SCAN && inserted < limit {
        let item = &items[index];
        index += 1;
        if !matches!(
            item.kind,
            CandidateKind::Chinese
                | CandidateKind::Code
                | CandidateKind::Sentence
                | CandidateKind::English
        ) {
            continue;
        }
        scanned += 1;
        // 英文词按小写查英文表（smile → 😀）
        let key = if item.kind == CandidateKind::English {
            item.text.to_lowercase()
        } else {
            item.text.clone()
        };
        let fresh: Vec<String> = table
            .lookup(&key)
            .filter(|entry| !items.iter().any(|c| c.text == *entry))
            .take(per_word)
            .map(str::to_owned)
            .collect();
        if fresh.is_empty() {
            continue;
        }
        let word = items[index - 1].text.clone();
        let syllables = items[index - 1].syllables.clone();
        let own_kind = items[index - 1].kind;
        while items.get(index).is_some_and(|next| {
            (own_kind != CandidateKind::English && next.kind == CandidateKind::English)
                || (next.kind.follows_word() && next.reading.as_deref() == Some(word.as_str()))
        }) {
            index += 1;
        }
        for entry in fresh {
            if inserted >= limit {
                break;
            }
            items.insert(
                index,
                Candidate {
                    text: entry,
                    kind,
                    syllables: syllables.clone(),
                    reading: Some(word.clone()),
                    translation: None,
                    aux_code: None,
                },
            );
            index += 1;
            inserted += 1;
        }
    }
}
