//! 候选窗预览：用 yiime-render 按主题、外观、排布画样例帧，并与主界面共享唯一 `Arc<FontLibrary>`；
//! 缓存上限 64 帧 / 24 MiB LRU，防止逐个预览多套皮肤时位图无限增长。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use bamboo_slip::FontLibrary;
use yiime_render::{DensityPreset, Frame, Layout, Pixmap, Renderer, Theme, sample};

/// 最多保留最近渲染过的 64 张候选窗预览位图（同时受 24 MiB 字节预算约束）。
const MAX_PREVIEW_CACHE: usize = 64;
const MAX_PREVIEW_BYTES: usize = 24 * 1024 * 1024;

/// 一张预览的参数：主题 id、深色、完整三档密度预设、排布、窗口内显示拼音行、显示几个候选、倍数、字号（位模式）与纯 Alpha 面板不透明度。
type PreviewKey = (
    String,
    bool,
    DensityPreset,
    bool,
    bool,
    usize,
    u32,
    [u32; 2],
    Option<u8>,
);

/// 「主题自定义」实时预览缓存键：以主题内容指纹区分未改名但已调色/改几何的实时帧。
type StudioKey = (String, u64, u8, usize, usize, u32);

/// 共享 64 帧 / 24 MiB LRU 缓存键（外观页缩略图与 Theme Studio 实时预览复用同一容量上限）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum CacheKey {
    Preview(PreviewKey),
    Studio(StudioKey),
}

impl CacheKey {
    fn theme_id(&self) -> &str {
        match self {
            Self::Preview(k) => &k.0,
            Self::Studio(k) => &k.0,
        }
    }
}

pub struct Previews {
    renderer: Option<Renderer>,
    cache: HashMap<CacheKey, Arc<Pixmap>>,
    order: VecDeque<CacheKey>,
    bytes: usize,
}

impl Previews {
    /// 延迟初始化渲染器：等待 `Settings::setup` 注入与界面共用的 `Arc<FontLibrary>`，避免启动时重复加载系统字体。
    pub fn new() -> Self {
        Self {
            renderer: None,
            cache: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
        }
    }

    /// 注入界面已加载好的只读字体库；若尚无渲染器则立即创建。
    pub fn init_library(&mut self, library: Arc<FontLibrary>) {
        if self.renderer.is_none() {
            self.renderer = Some(Renderer::new(library));
        }
    }

    /// 按需确保渲染器就绪（如无 UI `setup` 的离屏测试），优先使用系统字体库回退。
    fn ensure_renderer(&mut self) -> Option<&mut Renderer> {
        if self.renderer.is_none() {
            match FontLibrary::system("zh-CN") {
                Ok(library) => self.renderer = Some(Renderer::new(library)),
                Err(error) => {
                    tracing::warn!(%error, "字体库加载失败，不画候选窗预览");
                }
            }
        }
        self.renderer.as_mut()
    }

    /// 清掉某个主题的缩略图缓存（重新导入同名用户主题后立刻重画）。
    pub fn clear_theme(&mut self, id: &str) {
        let mut freed = 0usize;
        self.cache.retain(|key, px| {
            let keep = key.theme_id() != id;
            if !keep {
                freed = freed.saturating_add(px.data().len());
            }
            keep
        });
        self.bytes = self.bytes.saturating_sub(freed);
        self.order.retain(|key| key.theme_id() != id);
    }

    fn touch_existing(&mut self, key: &CacheKey) -> Option<Arc<Pixmap>> {
        let pixmap = self.cache.get(key).map(Arc::clone)?;
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
            self.order.push_back(key.clone());
        }
        Some(pixmap)
    }

    fn touch_or_insert(&mut self, key: CacheKey, pixmap: Arc<Pixmap>) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        if let Some(prev) = self.cache.remove(&key) {
            self.bytes = self.bytes.saturating_sub(prev.data().len());
        }
        self.bytes = self.bytes.saturating_add(pixmap.data().len());
        self.order.push_back(key.clone());
        self.cache.insert(key, pixmap);
        while self.order.len() > MAX_PREVIEW_CACHE
            || (self.bytes > MAX_PREVIEW_BYTES && self.order.len() > 1)
        {
            if let Some(oldest) = self.order.pop_front()
                && let Some(evicted) = self.cache.remove(&oldest)
            {
                self.bytes = self.bytes.saturating_sub(evicted.data().len());
            }
        }
    }

    /// `theme` 已换好外观与字号；`dark` 只用来区分缓存。画不出来时为 `None`。
    #[allow(clippy::too_many_arguments)]
    pub fn get(
        &mut self,
        theme: &Theme,
        dark: bool,
        horizontal: bool,
        preedit_in_window: bool,
        rows: usize,
        scale: f32,
        sizes: [f32; 2],
    ) -> Option<Arc<Pixmap>> {
        let key = CacheKey::Preview((
            theme.id().to_owned(),
            dark,
            theme.density(),
            horizontal,
            preedit_in_window,
            rows,
            scale.to_bits(),
            sizes.map(f32::to_bits),
            theme.panel_opacity(),
        ));
        if let Some(pixmap) = self.touch_existing(&key) {
            return Some(pixmap);
        }
        let renderer = self.ensure_renderer()?;
        renderer.load_theme_fonts(theme, |_| Vec::new());
        // 每张预览都从头画，不与上一张配对过渡
        renderer.forget();
        let layout = if horizontal {
            Layout::Horizontal
        } else {
            Layout::Vertical
        };
        let frame = shorter(rows, preedit_in_window);
        match renderer.render(&frame, layout, &theme.with_animations(false), scale) {
            Ok(rendered) => {
                let pixmap = Arc::new(rendered.pixmap);
                self.touch_or_insert(key, Arc::clone(&pixmap));
                Some(pixmap)
            }
            Err(error) => {
                tracing::warn!(%error, theme = theme.id(), "候选窗预览画不出来");
                None
            }
        }
    }
}

impl Previews {
    /// 仅查询缓存中是否已有拟合缩略图，不触发同步光栅化（用于外观页渐进式渲染）。
    #[allow(clippy::too_many_arguments)]
    pub fn peek_fitted(
        &mut self,
        theme: &Theme,
        dark: bool,
        horizontal: bool,
        preedit_in_window: bool,
        rows: usize,
        scale: f32,
        sizes: [f32; 2],
        fit: (f32, f32),
    ) -> Option<Arc<Pixmap>> {
        let base_key = CacheKey::Preview((
            theme.id().to_owned(),
            dark,
            theme.density(),
            horizontal,
            preedit_in_window,
            rows,
            scale.to_bits(),
            sizes.map(f32::to_bits),
            theme.panel_opacity(),
        ));
        if let Some(full) = self.touch_existing(&base_key) {
            let ratio = (fit.0 / full.width() as f32).min(fit.1 / full.height() as f32);
            if ratio >= 1.0 {
                return Some(full);
            }
            let ratio = ((ratio * 20.0).floor() / 20.0).max(0.05);
            let scaled_key = CacheKey::Preview((
                theme.id().to_owned(),
                dark,
                theme.density(),
                horizontal,
                preedit_in_window,
                rows,
                (scale * ratio).to_bits(),
                sizes.map(f32::to_bits),
                theme.panel_opacity(),
            ));
            return self.touch_existing(&scaled_key);
        }
        None
    }

    /// 同 [`Self::get`]，但要放进 `fit`（宽、高，像素）里：大了就按比例缩小倍数重画（字仍清楚），不拉伸位图。
    /// 缩放比按 5% 一档取，窗口拖动时不会每个像素宽度都重画一张。
    #[allow(clippy::too_many_arguments)]
    pub fn fitted(
        &mut self,
        theme: &Theme,
        dark: bool,
        horizontal: bool,
        preedit_in_window: bool,
        rows: usize,
        scale: f32,
        sizes: [f32; 2],
        fit: (f32, f32),
    ) -> Option<Arc<Pixmap>> {
        let full = self.get(
            theme,
            dark,
            horizontal,
            preedit_in_window,
            rows,
            scale,
            sizes,
        )?;
        let ratio = (fit.0 / full.width() as f32).min(fit.1 / full.height() as f32);
        if ratio >= 1.0 {
            return Some(full);
        }
        let ratio = ((ratio * 20.0).floor() / 20.0).max(0.05);
        self.get(
            theme,
            dark,
            horizontal,
            preedit_in_window,
            rows,
            scale * ratio,
            sizes,
        )
    }

    /// 渲染「主题自定义」实时真引擎预览（候选窗横/竖/单行条、悬浮状态条、符号面板、软键盘）。
    /// 复用共享 36 帧 LRU 缓存（以 `theme.cache_fingerprint()` 区分实时编辑后的主题状态）。
    #[allow(clippy::too_many_arguments)]
    pub fn render_studio(
        &mut self,
        theme: &Theme,
        view: crate::message::studio::StudioPreviewView,
        sample_idx: usize,
        selected_candidate: usize,
        scale: f32,
    ) -> Option<Arc<Pixmap>> {
        use crate::message::studio::StudioPreviewView;
        let view_id = match view {
            StudioPreviewView::CandidateVertical => 0,
            StudioPreviewView::CandidateHorizontal => 1,
            StudioPreviewView::CandidateStrip => 2,
            StudioPreviewView::Status => 3,
            StudioPreviewView::Panel => 4,
            StudioPreviewView::Keyboard => 5,
        };
        let key = CacheKey::Studio((
            theme.id().to_owned(),
            theme.cache_fingerprint(),
            view_id,
            sample_idx,
            selected_candidate,
            scale.to_bits(),
        ));
        if let Some(pixmap) = self.touch_existing(&key) {
            return Some(pixmap);
        }
        let renderer = self.ensure_renderer()?;
        renderer.load_theme_fonts(theme, |_| Vec::new());
        renderer.forget();
        let draw_theme = theme.with_animations(false);
        let pixmap = match view {
            StudioPreviewView::CandidateVertical
            | StudioPreviewView::CandidateHorizontal
            | StudioPreviewView::CandidateStrip => {
                let mut frame = studio_sample_frame(sample_idx);
                if !frame.rows.is_empty() {
                    frame.highlighted = Some(selected_candidate.min(frame.rows.len() - 1));
                }
                let layout = match view {
                    StudioPreviewView::CandidateHorizontal => Layout::Horizontal,
                    StudioPreviewView::CandidateStrip => Layout::Strip,
                    _ => Layout::Vertical,
                };
                Arc::new(
                    renderer
                        .render(&frame, layout, &draw_theme, scale)
                        .ok()?
                        .pixmap,
                )
            }
            StudioPreviewView::Status => {
                let cells = sample::status_cells();
                let mode = yiime_render::Mode {
                    input: "中".to_owned(),
                    full_width: true,
                    scheme: "逸码".to_owned(),
                    ..yiime_render::Mode::default()
                };
                Arc::new(
                    renderer
                        .render_status(&cells, &mode, &draw_theme, scale)
                        .ok()?
                        .rendered
                        .pixmap,
                )
            }
            StudioPreviewView::Panel => {
                let panel = sample::panel();
                Arc::new(
                    renderer
                        .render_panel(&panel, &draw_theme, scale)
                        .ok()?
                        .pixmap,
                )
            }
            StudioPreviewView::Keyboard => {
                let kb = sample::xiaohe_after_zh();
                Arc::new(
                    renderer
                        .render_keyboard(&kb, &draw_theme, scale, 0.72)
                        .ok()?
                        .pixmap,
                )
            }
        };
        self.touch_or_insert(key, Arc::clone(&pixmap));
        Some(pixmap)
    }
}

/// 5 组测试语料（常规拼音 / 英文释义 / 新词+云候选+纠错混排 / 长句整句 / 竹简竖排样例）。
fn studio_sample_frame(idx: usize) -> Frame {
    use yiime_render::{Preedit, Row, Tone};
    match idx % 5 {
        0 => {
            let mut f = sample::nihao();
            f.rows.truncate(5);
            f
        }
        1 => sample::nihao_with_sentence(),
        2 => {
            let mut f = sample::nihao();
            f.rows = vec![
                sample::annotated(0, "逸输入法", &[("新词", Tone::Fresh)], false),
                sample::annotated(1, "云端候选", &[("cloud", Tone::Gloss)], true),
                sample::annotated(2, "纠错建议", &[("typo", Tone::Pos)], false),
                sample::annotated(3, "主题配色", &[("theme", Tone::Gloss)], false),
                sample::annotated(4, "流畅输入", &[("phr.", Tone::Fresh)], false),
            ];
            f
        }
        3 => Frame {
            preedit: Some(Preedit::plain("yi'shu'ru'fa'zhu'ti'zi'ding'yi", 30)),
            rows: vec![
                Row::plain(1, "逸输入法主题自定义"),
                Row::plain(2, "输入法主题自定义"),
                Row::plain(3, "主题自定义"),
                Row::plain(4, "逸输入法"),
                Row::plain(5, "自定义"),
            ],
            highlighted: Some(0),
            footer: Some("1/3".to_owned()),
            next_page: true,
            ..Frame::default()
        },
        _ => Frame {
            preedit: Some(Preedit::plain("zhu'jian", 8)),
            rows: vec![
                sample::annotated(0, "竹简竖排", &[("classic", Tone::Gloss)], false),
                sample::annotated(1, "逐字成列", &[("layout", Tone::Fresh)], false),
                sample::annotated(2, "清风明月", &[], false),
                sample::annotated(3, "砚池墨香", &[], false),
                sample::annotated(4, "松窗听雨", &[], false),
            ],
            highlighted: Some(0),
            footer: Some("1/2".to_owned()),
            next_page: true,
            ..Frame::default()
        },
    }
}

/// 示例帧截短到最多 `rows` 条候选，并按 `preedit_in_window` 同步行内模式底端翻页预览（`WBD.17`）。
fn shorter(rows: usize, preedit_in_window: bool) -> Frame {
    let mut frame = sample::nihao();
    frame.rows.truncate(rows);
    if !preedit_in_window {
        frame.preedit = None;
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_cache_evicts_oldest_when_exceeding_capacity() {
        let mut previews = Previews::new();
        let px = Arc::new(Pixmap::new(4, 4).unwrap());
        let total = MAX_PREVIEW_CACHE + 4;
        for i in 0..total {
            let key = CacheKey::Preview((
                format!("theme-{i}"),
                false,
                DensityPreset::Comfortable,
                true,
                true,
                5,
                1.0f32.to_bits(),
                [14.0f32.to_bits(), 11.0f32.to_bits()],
                None,
            ));
            previews.touch_or_insert(key, Arc::clone(&px));
        }
        assert_eq!(previews.cache.len(), MAX_PREVIEW_CACHE);
        assert_eq!(previews.order.len(), MAX_PREVIEW_CACHE);
        assert!(!previews.cache.keys().any(|k| k.theme_id() == "theme-0"));
        assert!(!previews.cache.keys().any(|k| k.theme_id() == "theme-3"));
        assert!(previews.cache.keys().any(|k| k.theme_id() == "theme-4"));
        assert!(
            previews
                .cache
                .keys()
                .any(|k| k.theme_id() == format!("theme-{}", total - 1))
        );
    }
}
