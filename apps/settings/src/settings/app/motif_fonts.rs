use bamboo_slip::{FamilyId, FamilyList, FamilyTable};

pub(super) fn intern_motif_fonts(table: &mut FamilyTable) -> [FamilyId; 5] {
    [
        // 0: 青花瓷 — 秀丽楷书
        table.intern(&FamilyList(vec![
            "STKaiti".to_owned(),
            "KaiTi".to_owned(),
            "Kaiti SC".to_owned(),
            "Noto Serif CJK SC".to_owned(),
            "Microsoft YaHei UI".to_owned(),
            "PingFang SC".to_owned(),
        ])),
        // 1: 南竹 — 潇洒行楷
        table.intern(&FamilyList(vec![
            "STXingkai".to_owned(),
            "Xingkai SC".to_owned(),
            "DaYunKaiShu".to_owned(),
            "KaiTi".to_owned(),
            "Noto Serif CJK SC".to_owned(),
            "Microsoft YaHei UI".to_owned(),
            "PingFang SC".to_owned(),
        ])),
        // 2: 荷·江南 — 清隽舒体/仿宋
        table.intern(&FamilyList(vec![
            "FZShuTi".to_owned(),
            "STFangsong".to_owned(),
            "FangSong".to_owned(),
            "Songti SC".to_owned(),
            "Noto Serif CJK SC".to_owned(),
            "Microsoft YaHei UI".to_owned(),
            "PingFang SC".to_owned(),
        ])),
        // 3: 荷花韵 — 典雅隶书
        table.intern(&FamilyList(vec![
            "LiSu".to_owned(),
            "STLiti".to_owned(),
            "STKaiti".to_owned(),
            "KaiTi".to_owned(),
            "Noto Serif CJK SC".to_owned(),
            "Microsoft YaHei UI".to_owned(),
            "PingFang SC".to_owned(),
        ])),
        // 4: 澄青及其他 — 大运楷书
        table.intern(&FamilyList(vec![
            "DaYunKaiShu".to_owned(),
            "STKaiti".to_owned(),
            "KaiTi".to_owned(),
            "Noto Serif CJK SC".to_owned(),
            "Microsoft YaHei UI".to_owned(),
            "PingFang SC".to_owned(),
        ])),
    ]
}
