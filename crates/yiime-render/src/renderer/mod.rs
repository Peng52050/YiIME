//! 渲染器：一帧 + 排布 + 主题 → 位图。排版与 macOS 壳的 `CandidateView` 一致：顶部拼音行，竖排一行一个候选、横排排成一行。
//!
//! 先按帧和主题模板建一棵场景树（[`Scene`]），布局后算出点击区域，再交给引擎的 [`Stage`] 画、做过渡与动画。
//! 内部全用像素：主题里的点数进来先乘缩放倍数。

mod build;
mod cue;
mod decorations;
mod hit;
mod hud;
mod keyboard;
mod menu;
mod panel;
mod rendered;
pub(crate) mod status;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Color, FontLibrary, FontSpec, RenderError, Scene, Stage, TextPainter, TextStyle,
};

use crate::MaterialBacking;
use crate::frame::Frame;
use crate::layout::Layout;
use crate::theme::Theme;
use crate::theme::file::MaterialAppearance;

use build::Builder;

pub use cue::CharacterCue;
pub use hit::{HitRegion, HitTarget, PanelHit, PreeditHit};
pub use menu::MenuStyle;
pub use rendered::Rendered;
pub use status::{RenderedStatus, StatusCell};

/// 光学字号（点）：20 pt 以下 CoreText 给系统字体用的就是这一档。
const OPTICAL_SIZE: f32 = 17.0;

/// 候选词的文字样式名：状态条之外只有核对字体回退时直接用到。
const CANDIDATE_FONT: &str = "candidate";

/// 带字节上限的双代布局测量缓存：零 `String` 分配 `u64` 哈希键 + `hot`/`cold` 平滑淘汰（`WAZ.7`）。
const DEFAULT_MEASURE_CACHE_MAX_BYTES: usize = 256 * 1024;

fn measure_key(text: &str, size_bits: u32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    size_bits.hash(&mut h);
    h.finish()
}

struct MeasureCache {
    hot: HashMap<u64, f32>,
    cold: HashMap<u64, f32>,
    hot_bytes: usize,
    max_bytes: usize,
}

impl MeasureCache {
    fn new(max_bytes: usize) -> Self {
        Self {
            hot: HashMap::new(),
            cold: HashMap::new(),
            hot_bytes: 0,
            max_bytes,
        }
    }

    fn get(&self, text: &str, size_bits: u32) -> Option<f32> {
        let key = measure_key(text, size_bits);
        self.hot
            .get(&key)
            .copied()
            .or_else(|| self.cold.get(&key).copied())
    }

    fn insert(&mut self, text: &str, size_bits: u32, width: f32) {
        let entry_bytes = 24usize;
        if self.max_bytes == 0 || entry_bytes > self.max_bytes {
            return;
        }
        let half = (self.max_bytes / 2).max(entry_bytes);
        if self.hot_bytes + entry_bytes > half {
            self.cold = std::mem::take(&mut self.hot);
            self.hot_bytes = 0;
        }
        let key = measure_key(text, size_bits);
        if self.hot.insert(key, width).is_none() {
            self.hot_bytes += entry_bytes;
        }
    }

    fn clear(&mut self) {
        self.hot.clear();
        self.cold.clear();
        self.hot_bytes = 0;
    }
}

/// 有界离屏位图池（`WAZ.7`）：最多保留 2 张且单张 `<= 2 MiB`，避免重复零初始化分配。
const PIXMAP_POOL_CAP: usize = 2;
const PIXMAP_POOL_MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct PixmapPool {
    slots: Vec<bamboo_slip::Pixmap>,
}

impl PixmapPool {
    fn take(&mut self, width: u32, height: u32) -> Option<bamboo_slip::Pixmap> {
        let idx = self
            .slots
            .iter()
            .position(|pm| pm.width() == width && pm.height() == height)?;
        let mut pm = self.slots.swap_remove(idx);
        pm.data_mut().fill(0);
        Some(pm)
    }

    fn recycle(&mut self, pixmap: bamboo_slip::Pixmap) {
        if pixmap.data().len() > PIXMAP_POOL_MAX_BYTES {
            return;
        }
        if self.slots.len() >= PIXMAP_POOL_CAP {
            self.slots.remove(0);
        }
        self.slots.push(pixmap);
    }

    fn clear(&mut self) {
        self.slots.clear();
    }
}

pub struct Renderer {
    /// 引擎：画位图、留上一帧做过渡与动画。
    stage: Stage,

    /// 字节封顶的文字宽度测量缓存。
    measure_cache: MeasureCache,

    /// 有界位图复用池（`WAZ.7`）。
    pixmap_pool: PixmapPool,

    /// 上一帧候选窗的点击区域，动画帧照抄（布局不变）。
    hits: Vec<HitRegion>,

    /// 上一帧拼音行各字之间的位置，动画帧照抄。
    preedit: Option<PreeditHit>,

    /// 壳能在窗口底下垫系统材质（见 [`Self::set_material_support`]）。
    material_support: bool,

    /// 壳的系统模糊材质不自带底色着色时（如 Windows `ACCENT_ENABLE_BLURBEHIND`），由位图保留并绘制半透底色的不透明度百分比。
    material_tint_opacity: Option<u8>,

    /// 壳的材质圆角是系统定死的（像 Windows 11 的窗口圆角）：点，见 [`Self::set_material_corner_radius`]。
    material_corner: Option<f32>,

    /// 上一帧要垫的材质，动画帧照抄。
    material: Option<MaterialBacking>,
}

impl Renderer {
    pub fn new(library: impl Into<Arc<FontLibrary>>) -> Self {
        let mut stage = Stage::new(library);
        stage.text().set_optical_size(Some(OPTICAL_SIZE));
        Self {
            stage,
            measure_cache: MeasureCache::new(DEFAULT_MEASURE_CACHE_MAX_BYTES),
            pixmap_pool: PixmapPool::default(),
            hits: Vec::new(),
            preedit: None,
            material_support: false,
            material_tint_opacity: None,
            material_corner: None,
            material: None,
        }
    }

    /// 壳能不能在窗口底下垫系统材质。能的话，写了 `material` 的主题不画窗口底色与投影，
    /// 由 [`Rendered::material`] 告诉壳垫哪种、圆角多大、文字深浅跟谁；不能的话照旧画主题的 `fill`。
    pub fn set_material_support(&mut self, supported: bool) {
        self.material_support = supported;
    }

    /// 壳的系统模糊材质不自带底色着色时（如 Windows `ACCENT_ENABLE_BLURBEHIND` 忽略 `GradientColor`），
    /// 传入 `Some(opacity_pct)` 让位图保留主题根面板 `@surface` 底色并按 `74%..=96%` 保底不透明度绘制毛玻璃着色；
    /// 壳自带系统材质着色（如 macOS `NSVisualEffectView`）时保持 `None`（缺省）。
    pub fn set_material_tint_opacity(&mut self, opacity_pct: Option<u8>) {
        self.material_tint_opacity = opacity_pct;
    }

    /// 壳垫的材质圆角由系统定死、不能按主题裁时（Windows 11 的 DWM 窗口圆角），告诉渲染器这个圆角（点）：
    /// 垫了材质时根节点的圆角换成它，描边与系统裁出的形状对齐。`None`（缺省）照主题写的圆角。
    pub fn set_material_corner_radius(&mut self, radius: Option<f32>) {
        self.material_corner = radius;
    }

    pub(super) fn material_backing(
        theme: &Theme,
        spec: &crate::theme::file::MaterialSpec,
        radius_px: f32,
    ) -> MaterialBacking {
        let locked_dark = theme.locked_dark();
        MaterialBacking {
            kind: spec.kind,
            radius: radius_px,
            // 锁定了外观的主题只有一套颜色，跟不了
            follows_backdrop: spec.appearance() == MaterialAppearance::Auto
                && locked_dark.is_none(),
            locked_dark,
        }
    }

    fn text(&mut self) -> &mut TextPainter {
        self.stage.text()
    }

    /// 空闲时清空底层整形、位图池与字形位图缓存。
    pub fn clear_cache(&mut self) {
        self.stage.text().clear_cache();
        self.measure_cache.clear();
        self.pixmap_pool.clear();
        self.preedit = None;
    }

    /// 回收一帧不再使用的离屏位图至有界池（超 2 MiB 自动丢弃，`WAZ.7`）。
    pub fn recycle_pixmap(&mut self, pixmap: bamboo_slip::Pixmap) {
        self.pixmap_pool.recycle(pixmap);
    }

    /// 从有界池取回精确匹配尺寸且已清零透明的离屏位图（`WAZ.7`）。
    pub fn take_pooled_pixmap(&mut self, width: u32, height: u32) -> Option<bamboo_slip::Pixmap> {
        self.pixmap_pool.take(width, height)
    }

    /// 汉字用哪个地区的字形：`zh-CN`、`zh-TW`、`zh-HK`、`ja`、`ko`…，跟着用户正在打的文字走，不跟界面语言。
    /// 各个 `render_*` 按帧数据里的 `locale`（[`crate::Mode::locale`]、[`crate::PanelFrame::locale`]、[`crate::Keyboard::locale`]）自动设；换了才重建字体系统。
    pub fn set_locale(&mut self, locale: &str) {
        self.text().set_locale(locale);
    }

    /// 帧里写了 locale 才换；空的保持现状。
    fn follow_locale(&mut self, locale: &str) {
        if !locale.is_empty() {
            self.set_locale(locale);
        }
    }

    /// 加载随包或便携目录的额外字体文件（例如 `user/fonts/`），无需安装到系统即可作候选字体与生僻字回退。
    pub fn load_extra_fonts(&mut self, files: &[PathBuf]) {
        if !files.is_empty() {
            self.text().load_fonts(files);
        }
    }

    /// 加载主题要的字体：随主题带的文件，加上样式里写到、字体库里还没有的系统字族（`family_files` 由壳按平台的字体登记查文件）。
    /// 换主题时调；同一个文件只加载一次。字体没装的样式按回退链往后找，最后用界面字体。
    pub fn load_theme_fonts(
        &mut self,
        theme: &Theme,
        mut family_files: impl FnMut(&str) -> Vec<PathBuf>,
    ) {
        self.text().load_fonts(theme.font_files());
        for family in theme.font_families() {
            if !self.text().has_family(&family) {
                self.text().load_fonts(&family_files(&family));
            }
        }
    }

    /// 画一帧。`scale` 是点 → 像素的倍数（Retina 为 2）；位图按画出范围开（投影、伸出的装饰），根节点的盒子是内容区。
    /// 主题里带过渡的节点与上一帧配对，位置变了就从旧位置出发，[`Rendered::next_frame`] 告诉壳多久后要下一帧。
    pub fn render(
        &mut self,
        frame: &Frame,
        layout: Layout,
        theme: &Theme,
        scale: f32,
    ) -> Result<Rendered, RenderError> {
        self.render_at(frame, layout, theme, scale, Instant::now())
    }

    /// 同 [`Self::render`]，并可按可见候选和字符位置叠加不依赖颜色的单字标记。
    pub fn render_with_character_cue(
        &mut self,
        frame: &Frame,
        layout: Layout,
        theme: &Theme,
        scale: f32,
        cue: Option<CharacterCue>,
    ) -> Result<Rendered, RenderError> {
        self.render_candidate_at(frame, layout, theme, scale, Instant::now(), cue)
    }

    /// 同 [`Self::render`]，时间由调用方给（测试用固定时刻）。
    pub fn render_at(
        &mut self,
        frame: &Frame,
        layout: Layout,
        theme: &Theme,
        scale: f32,
        now: Instant,
    ) -> Result<Rendered, RenderError> {
        self.render_candidate_at(frame, layout, theme, scale, now, None)
    }

    fn render_candidate_at(
        &mut self,
        frame: &Frame,
        layout: Layout,
        theme: &Theme,
        scale: f32,
        now: Instant,
        cue: Option<CharacterCue>,
    ) -> Result<Rendered, RenderError> {
        self.follow_locale(&frame.mode.locale);
        self.text().use_families(theme.families());
        self.stage.set_animations(theme.animations());
        let material = theme
            .file()
            .material
            .as_ref()
            .filter(|_| self.material_support && theme.has_material());
        let mut scene = Scene::new();
        let mut builder = Builder {
            scene: &mut scene,
            theme,
            scale,
            text: self.stage.text(),
            cell_nodes: Vec::new(),
            candidate_nodes: Vec::new(),
            sense_nodes: Vec::new(),
            action_nodes: Vec::new(),
            preedit_node: None,
            cue_target: cue.and_then(|cue| cue::CueTarget::from_frame(frame, cue)),
            cue_glyph: None,
            material_root: material.map(|spec| spec.tint.clone()),
            material_tint_opacity: self.material_tint_opacity,
            material_corner: theme.corner_radius().or(self.material_corner),
            root_radius: 0.0,
            root_built: false,
        };
        let root = builder.window(frame, layout)?;
        let root_radius = builder.root_radius;
        self.material = material.map(|spec| Self::material_backing(theme, spec, root_radius));
        let nodes = HitNodes {
            candidates: builder.candidate_nodes,
            senses: builder.sense_nodes,
            actions: builder.action_nodes,
        };
        let preedit_node = builder.preedit_node;
        let cue_glyph = builder.cue_glyph;
        let highlighted_node = frame.highlighted.and_then(|hi| {
            nodes
                .candidates
                .iter()
                .find(|(idx, _)| *idx == hi)
                .map(|(_, node)| *node)
        });
        let mut content = scene.layout(root, self.stage.text())?;
        let mut relayout = false;
        if let Some(cue) = cue_glyph
            && cue.append(&mut scene, root, scale)?
        {
            relayout = true;
        }
        if hud::append_overlays(
            &mut scene,
            root,
            content.0,
            content.1,
            frame,
            theme,
            highlighted_node,
            scale,
        )? {
            relayout = true;
        }
        if relayout {
            content = scene.layout(root, self.stage.text())?;
        }
        self.hits = hit_regions(&scene, root, &nodes, scale)?;
        self.preedit = match preedit_node {
            Some((node, edges)) => {
                let (x, y, _, height) = scene.rect_in(node, root)?;
                Some(PreeditHit {
                    y,
                    height,
                    edges: edges.into_iter().map(|edge| x + edge).collect(),
                })
            }
            None => None,
        };
        // 排布变了位置不可比，不与上一帧配对过渡
        let painted = self
            .stage
            .present(scene, root, content, layout as u64, scale, now)?;
        Ok(Rendered::new(painted, self.hits.clone())
            .with_material(self.material)
            .with_preedit(self.preedit.clone()))
    }

    /// 跟随系统的「减少动态效果」：开着时过渡直接跳到终点。
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        self.stage.set_reduce_motion(reduce);
    }

    /// 忘掉上一帧（窗口隐藏时调）：下次显示不从旧位置过渡，循环动画从头播。
    pub fn forget(&mut self) {
        self.stage.forget();
    }

    /// 有过渡或循环动画在播时，按 `now` 重画一帧（不重建树、不排版）；没有在播的返回 `None`。
    pub fn tick_at(&mut self, now: Instant) -> Result<Option<Rendered>, RenderError> {
        let painted = self.stage.tick_at(now)?;
        Ok(painted.map(|painted| {
            Rendered::new(painted, self.hits.clone())
                .with_material(self.material)
                .with_preedit(self.preedit.clone())
        }))
    }

    /// 同 [`Self::tick_at`]，用当前时间。
    pub fn tick(&mut self) -> Result<Option<Rendered>, RenderError> {
        self.tick_at(Instant::now())
    }

    /// 量一段文字在 `size` 点字号下的宽度（点），与原生排版的数值对照用。
    pub fn measure_points(&mut self, text: &str, size: f32) -> f32 {
        let size_bits = size.to_bits();
        if let Some(cached) = self.measure_cache.get(text, size_bits) {
            return cached;
        }
        let style = TextStyle::new(FontSpec::new(size, size), size, Color::rgb(0, 0, 0), 1.0);
        let width = self.text().measure(text, &style).width;
        self.measure_cache.insert(text, size_bits, width);
        width
    }

    /// 每个字形用到的字族名（按候选词的字号），验证回退链用。
    pub fn trace_families(&mut self, text: &str, theme: &Theme) -> Vec<String> {
        self.text().use_families(theme.families());
        let font = theme.font(CANDIDATE_FONT);
        let style = TextStyle::new(font, font.size, Color::rgb(0, 0, 0), theme.text_gamma());
        self.text().trace_families(text, &style)
    }
}

/// 点击区域对应的场景节点，实例化时收集。
struct HitNodes {
    candidates: Vec<(usize, NodeId)>,

    senses: Vec<(usize, usize, NodeId)>,

    actions: Vec<(HitTarget, NodeId)>,
}

/// 翻页箭头这类小图标的点击区域往外放几点，免得难点中；和候选重叠的地方候选先命中。
const ACTION_SLOP: f32 = 4.0;

/// 各候选、各条译词与写了 `action` 的节点的点击区域（内容区像素）：同一个目标的节点取外接矩形，
/// 译词排在前面先命中，`action` 排在最后。
fn hit_regions(
    scene: &Scene,
    root: NodeId,
    nodes: &HitNodes,
    scale: f32,
) -> Result<Vec<HitRegion>, RenderError> {
    let mut regions: Vec<HitRegion> = Vec::new();
    let mut add = |target: HitTarget, node: NodeId| -> Result<(), RenderError> {
        let rect = scene.rect_in(node, root)?;
        match regions.iter_mut().find(|region| region.target == target) {
            Some(region) => *region = region.union(rect),
            None => regions.push(HitRegion {
                x: rect.0,
                y: rect.1,
                width: rect.2,
                height: rect.3,
                target,
            }),
        }
        Ok(())
    };
    for &(candidate, sense, node) in &nodes.senses {
        add(HitTarget::Translation { candidate, sense }, node)?;
    }
    for &(candidate, node) in &nodes.candidates {
        add(HitTarget::Candidate(candidate), node)?;
    }
    for &(target, node) in &nodes.actions {
        add(target, node)?;
    }
    let slop = ACTION_SLOP * scale;
    let actions = regions.iter_mut().filter(|region| {
        nodes
            .actions
            .iter()
            .any(|(target, _)| *target == region.target)
    });
    for region in actions {
        region.x -= slop;
        region.y -= slop;
        region.width += 2.0 * slop;
        region.height += 2.0 * slop;
    }
    Ok(regions)
}

#[cfg(test)]
mod measure_cache_tests {
    use super::*;

    #[test]
    fn measure_cache_hits_evicts_at_cap_and_clears() {
        let mut cache = MeasureCache::new(80);
        cache.insert("abcd", 12.0_f32.to_bits(), 40.0);
        assert_eq!(cache.get("abcd", 12.0_f32.to_bits()), Some(40.0));
        cache.insert("efgh", 12.0_f32.to_bits(), 42.0);
        assert_eq!(cache.get("efgh", 12.0_f32.to_bits()), Some(42.0));
        // Third entry rotates the hot generation into cold and evicts the oldest entry.
        cache.insert("ijkl", 12.0_f32.to_bits(), 44.0);
        assert_eq!(cache.get("abcd", 12.0_f32.to_bits()), None);
        assert_eq!(cache.get("efgh", 12.0_f32.to_bits()), Some(42.0));
        assert_eq!(cache.get("ijkl", 12.0_f32.to_bits()), Some(44.0));
        cache.clear();
        assert_eq!(cache.hot_bytes, 0);
        assert!(cache.hot.is_empty() && cache.cold.is_empty());
        assert_eq!(cache.get("ijkl", 12.0_f32.to_bits()), None);
    }

    #[test]
    fn waz7_pixmap_pool_reuses_zeroed_evicts_at_cap_and_rejects_oversized() {
        let mut pool = PixmapPool::default();
        let mut pm1 = bamboo_slip::Pixmap::new(64, 32).unwrap();
        pm1.data_mut().fill(200);
        pool.recycle(pm1);
        let reused = pool.take(64, 32).expect("same-size pixmap reused");
        assert!(reused.data().iter().all(|&b| b == 0));

        // 超大位图（1024x1024x4 = 4 MiB > 2 MiB）直接拒收
        let huge = bamboo_slip::Pixmap::new(1024, 1024).unwrap();
        pool.recycle(huge);
        assert!(pool.slots.is_empty());

        // 容量封顶 2，淘汰最旧
        pool.recycle(bamboo_slip::Pixmap::new(16, 16).unwrap());
        pool.recycle(bamboo_slip::Pixmap::new(32, 32).unwrap());
        pool.recycle(bamboo_slip::Pixmap::new(48, 48).unwrap());
        assert_eq!(pool.slots.len(), 2);
        assert!(pool.take(16, 16).is_none());
        assert!(pool.take(32, 32).is_some());
        pool.clear();
        assert!(pool.slots.is_empty());
    }
}
