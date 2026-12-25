//! 候选窗预览：用 yiime-render 按主题、外观、排布画样例帧，并与主界面共享唯一 `Arc<FontLibrary>`；
//! 缓存上限 16 帧 LRU，防止逐个预览多套皮肤时位图无限增长。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use bamboo_slip::FontLibrary;
use yiime_render::{Frame, Layout, Pixmap, Renderer, Theme, sample};

/// 最多保留最近渲染过的 36 张候选窗预览位图（严格覆盖单页 16 张卡片 + 顶部主预览，消除切页与悬停 LRU 颠簸）。
const MAX_PREVIEW_CACHE: usize = 36;

/// 一张预览的参数：主题 id、深色、紧凑面板、排布、窗口内显示拼音行、显示几个候选、倍数与字号（位模式）。
type PreviewKey = (String, bool, bool, bool, bool, usize, u32, [u32; 2]);

pub struct Previews {
    renderer: Option<Renderer>,
    cache: HashMap<PreviewKey, Arc<Pixmap>>,
    order: VecDeque<PreviewKey>,
}

impl Previews {
    /// 延迟初始化渲染器：等待 `Settings::setup` 注入与界面共用的 `Arc<FontLibrary>`，避免启动时重复加载系统字体。
    pub fn new() -> Self {
        Self {
            renderer: None,
            cache: HashMap::new(),
            order: VecDeque::new(),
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
        self.cache.retain(|key, _| key.0 != id);
        self.order.retain(|key| key.0 != id);
    }

    fn touch_or_insert(&mut self, key: PreviewKey, pixmap: Arc<Pixmap>) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
        self.cache.insert(key, pixmap);
        while self.order.len() > MAX_PREVIEW_CACHE {
            if let Some(oldest) = self.order.pop_front() {
                self.cache.remove(&oldest);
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
        let key = (
            theme.id().to_owned(),
            dark,
            theme.is_compact(),
            horizontal,
            preedit_in_window,
            rows,
            scale.to_bits(),
            sizes.map(f32::to_bits),
        );
        if let Some(pixmap) = self.cache.get(&key).map(Arc::clone) {
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                self.order.remove(pos);
                self.order.push_back(key);
            }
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
        let base_key = (
            theme.id().to_owned(),
            dark,
            theme.is_compact(),
            horizontal,
            preedit_in_window,
            rows,
            scale.to_bits(),
            sizes.map(f32::to_bits),
        );
        if let Some(full) = self.cache.get(&base_key).map(Arc::clone) {
            let ratio = (fit.0 / full.width() as f32).min(fit.1 / full.height() as f32);
            if ratio >= 1.0 {
                return Some(full);
            }
            let ratio = ((ratio * 20.0).floor() / 20.0).max(0.05);
            let scaled_key = (
                theme.id().to_owned(),
                dark,
                theme.is_compact(),
                horizontal,
                preedit_in_window,
                rows,
                (scale * ratio).to_bits(),
                sizes.map(f32::to_bits),
            );
            return self.cache.get(&scaled_key).map(Arc::clone);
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
            let key = (
                format!("theme-{i}"),
                false,
                false,
                true,
                true,
                5,
                1.0f32.to_bits(),
                [14.0f32.to_bits(), 11.0f32.to_bits()],
            );
            previews.touch_or_insert(key, Arc::clone(&px));
        }
        assert_eq!(previews.cache.len(), MAX_PREVIEW_CACHE);
        assert_eq!(previews.order.len(), MAX_PREVIEW_CACHE);
        assert!(!previews.cache.keys().any(|k| k.0 == "theme-0"));
        assert!(!previews.cache.keys().any(|k| k.0 == "theme-3"));
        assert!(previews.cache.keys().any(|k| k.0 == "theme-4"));
        assert!(
            previews
                .cache
                .keys()
                .any(|k| k.0 == format!("theme-{}", total - 1))
        );
    }
}
