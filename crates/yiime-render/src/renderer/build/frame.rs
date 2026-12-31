//! 框：flex 排子节点；带 `table` 时排成表格——`repeat` 出来的每份组件是一行，它的子节点依次是各列。
//!
//! 表格各列取各行最宽，最后补一列 `1fr` 吃掉剩余宽度，这样 `span: row` 的节点（高亮条）能横跨整个表格宽；
//! 列间距由各格的外边距给（grid 的 gap 会让补的那一列也多出一个间距）。

use bamboo_slip::taffy::prelude::{FromFr, TaffyAuto, TaffyGridLine, minmax};
use bamboo_slip::taffy::{
    AlignContent, AlignItems, Display, GridPlacement, GridTemplateComponent, JustifyContent, Line,
    MaxTrackSizingFunction, MinTrackSizingFunction, NodeId, Style,
};

use super::layout_style;
use super::{Builder, Context};
use crate::theme::Theme;
use crate::theme::file::ColorSpec;
use crate::theme::file::node::{
    BoxSpec, Edges, FillSpec, Length, NodeKind, NodeSpec, RepeatSpec, Span, StopSpec,
};
use bamboo_slip::Color;
use bamboo_slip::RenderError;
use bamboo_slip::{BoxPaint, Fill, NineSlice, SliceRepeat, Visual};

impl Builder<'_> {
    pub(super) fn frame(
        &mut self,
        spec: &NodeSpec,
        layout: &BoxSpec,
        ctx: Context,
        out: &mut Vec<NodeId>,
    ) -> Result<(), RenderError> {
        let NodeKind::Frame {
            direction,
            fill,
            border,
            radius,
            table,
            children,
        } = &spec.kind
        else {
            return Ok(());
        };
        let is_root = !self.root_built;
        self.root_built = true;
        let mut layout = self.compact_box(layout, is_root);
        // WAN.4: 可选 1.5pt 挤压高亮呼吸感（仅作用于高亮候选节点，未开启时零像素变化）。
        if !is_root && self.theme.squeeze_highlight() && ctx.holds("highlighted") {
            let squeeze = if self.theme.density().is_ultra() {
                0.5_f32
            } else if self.theme.is_compact() {
                1.0_f32
            } else {
                1.5_f32
            };
            let mut pad = layout.padding.unwrap_or(Edges {
                top: Length::Points(0.0),
                right: Length::Points(0.0),
                bottom: Length::Points(0.0),
                left: Length::Points(0.0),
            });
            for edge in [&mut pad.left, &mut pad.right] {
                if let Length::Points(p) = edge {
                    *p = (*p + squeeze).max(squeeze);
                }
            }
            layout.padding = Some(pad);
        }
        let layout = &layout;
        // 第一个实例化的框就是窗口根节点
        let material = self.material_root.take();
        let tint_alpha = if material.is_some() {
            self.material_tint_opacity.map(glass_tint_alpha)
        } else if is_root {
            self.theme.panel_opacity().map(panel_surface_alpha)
        } else {
            None
        };
        let radius = match (&material, self.material_corner) {
            (Some(_), Some(corner)) => corner,
            _ => *radius,
        };
        if material.is_some() {
            self.root_radius = radius * self.scale;
        }
        let fill = match &material {
            Some(Some(tint)) => Some(FillSpec::Color(tint.clone())),
            Some(None) if tint_alpha.is_some() => fill.clone(),
            Some(None) => None,
            None => fill.clone(),
        };
        let resolved_fill = fill
            .as_ref()
            .and_then(|fill| self.fill(fill, ctx))
            .map(|f| match tint_alpha {
                Some(alpha) => apply_glass_tint_alpha(f, alpha),
                None => f,
            });
        let visual = if resolved_fill.is_some() || border.is_some() {
            Visual::Box(BoxPaint {
                fill: resolved_fill,
                border: border
                    .as_ref()
                    .map(|border| (border.width * self.scale, self.color(&border.color, ctx))),
                radius: radius * self.scale,
            })
        } else {
            Visual::Group
        };
        let base = layout_style::from_box(layout, self.scale);
        let node = match table {
            Some(table) => {
                let (cells, columns) = self.table_cells(children, ctx)?;
                let mut template = vec![GridTemplateComponent::AUTO; columns];
                template.push(GridTemplateComponent::from_fr(1.0));
                let normal_height = table.row_height * self.theme.candidate_scale();
                let row_height = if self.theme.cells_vertical() {
                    // WAN.4: 竹简竖列预设 —— 为竖列字符预留均衡韵律行高。
                    let min_height = self.theme.font("candidate").line_height + 4.0;
                    normal_height.max(min_height)
                } else if self.theme.is_compact() {
                    let min_height = self.theme.font("candidate").line_height;
                    // C-1 / UI-03: 统一引用 `DensityPreset::row_height_scale()` 单一真源，杜绝硬编码双份系数漂移。
                    let factor = self.theme.density().row_height_scale();
                    // 外部主题已高度紧凑时取 min(normal_height)，防止紧凑模式反而变高。
                    (normal_height * factor).max(min_height).min(normal_height)
                } else {
                    normal_height
                };
                let row_px = if self.theme.density().is_ultra() {
                    (row_height * self.scale).round()
                } else {
                    row_height * self.scale
                };
                let style = Style {
                    display: Display::Grid,
                    grid_template_columns: template,
                    // 行高至少是主题写的（随设置里的候选字号缩放），内容更高时撑开，不会压到下一行
                    grid_auto_rows: vec![minmax(
                        MinTrackSizingFunction::length(row_px),
                        MaxTrackSizingFunction::auto(),
                    )],
                    justify_content: JustifyContent::START,
                    align_content: AlignContent::START,
                    align_items: AlignItems::START,
                    justify_items: AlignItems::START,
                    ..base
                };
                self.scene.node(style, visual, &cells)?
            }
            None => {
                let mut nodes = Vec::with_capacity(children.len());
                for child in children {
                    match self.matrix(child, layout.gap, ctx)? {
                        Some(grid) => nodes.push(grid),
                        None => self.node(child, ctx, &BoxSpec::default(), &mut nodes)?,
                    }
                }
                self.scene
                    .node(layout_style::flex(base, *direction), visual, &nodes)?
            }
        };
        // 垫了材质的窗口由系统画阴影
        self.apply_layer(node, layout, ctx, material.is_none());
        out.push(node);
        Ok(())
    }

    /// 紧凑 / 极紧凑模式下收紧外边距、内边距、间距与最小宽度，提升候选词在面板中的显示占比。
    pub(super) fn compact_box(&self, spec: &BoxSpec, is_root: bool) -> BoxSpec {
        let density = self.theme.density();
        if !density.is_compact() {
            return spec.clone();
        }
        let ultra = density.is_ultra();
        let snap = |v: f32| {
            if ultra && self.scale > 0.0 {
                (v * self.scale).round() / self.scale
            } else {
                v
            }
        };
        let scale_len = |len: Length, factor: f32, floor: f32| match len {
            Length::Points(p) if p > 0.0 => Length::Points(snap((p * factor).max(floor).min(p))),
            other => other,
        };
        let scale_edges = |edges: Edges, h_factor: f32, v_factor: f32, floor: f32| Edges {
            top: scale_len(edges.top, v_factor, floor),
            right: scale_len(edges.right, h_factor, floor),
            bottom: scale_len(edges.bottom, v_factor, floor),
            left: scale_len(edges.left, h_factor, floor),
        };
        // C-1 / UI-03 / UI-06: 直接以 `DensityPreset::spacing_scale()` 为唯一真源（消除双重相乘压至 0.40x）。
        let s = density.spacing_scale();
        let (h_pad, v_pad, floor) = match (is_root, ultra) {
            (true, true) => (s, s * 0.90, 2.0),
            (true, false) => (s, s * 0.92, 2.5),
            (false, true) => (s, s * 0.90, 1.5),
            (false, false) => (s, s * 0.92, 2.0),
        };
        let (m_h, m_v, m_floor, gap_factor, min_w_factor) = if ultra {
            (s, s * 0.88, 1.0, s * 0.88, 0.85)
        } else {
            (s, s * 0.92, 1.5, s * 0.92, 0.90)
        };
        BoxSpec {
            margin: spec
                .margin
                .map(|edges| scale_edges(edges, m_h, m_v, m_floor)),
            padding: spec
                .padding
                .map(|edges| scale_edges(edges, h_pad, v_pad, floor)),
            gap: spec.gap.map(|g| {
                if g > 0.0 {
                    snap((g * gap_factor).max(if ultra { 0.0 } else { 0.5 }).min(g))
                } else {
                    g
                }
            }),
            min_width: if is_root {
                spec.min_width
                    .map(|w| snap((w * min_w_factor).max(88.0).min(w)))
            } else {
                spec.min_width
            },
            ..spec.clone()
        }
    }

    /// 填充写法 → 画法，颜色按当前数据与外观取值。
    fn fill(&self, fill: &FillSpec, ctx: Context) -> Option<Fill> {
        resolve_fill(self.theme, self.scale, fill, |color| self.color(color, ctx))
    }

    /// 表格的格子（已放好行列）与列数。
    fn table_cells(
        &mut self,
        children: &[NodeSpec],
        ctx: Context,
    ) -> Result<(Vec<NodeId>, usize), RenderError> {
        let theme = self.theme;
        let mut cells = Vec::new();
        let mut columns = 0;
        for child in children {
            if child.when.as_deref().is_some_and(|when| !ctx.holds(when)) {
                continue;
            }
            let NodeKind::Repeat { bind, component } = &child.kind else {
                continue;
            };
            let (Some(rows), Some(component)) =
                (ctx.list(bind), theme.file().components.get(component))
            else {
                continue;
            };
            let NodeKind::Frame {
                children: row_cells,
                ..
            } = &component.kind
            else {
                continue;
            };
            for (i, row) in rows.iter().enumerate() {
                let row_ctx = ctx.with_row(row, i, rows.len());
                // 倒着排：第一个候选放进最后一行
                let line = if ctx.frame.reversed {
                    rows.len() - i
                } else {
                    i + 1
                };
                let grid_row = Line {
                    start: GridPlacement::from_line_index(line as i16),
                    end: GridPlacement::AUTO,
                };
                let mut column = 0;
                let mut aligned = Vec::with_capacity(row_cells.len());
                for cell in row_cells {
                    let mut built = Vec::with_capacity(1);
                    self.node(cell, row_ctx, &BoxSpec::default(), &mut built)?;
                    let span = cell.layout.span == Some(Span::Row);
                    for node in built {
                        let grid_column = if span {
                            Line {
                                start: GridPlacement::from_line_index(1),
                                end: GridPlacement::from_line_index(-1),
                            }
                        } else {
                            column += 1;
                            Line {
                                start: GridPlacement::from_line_index(column as i16),
                                end: GridPlacement::AUTO,
                            }
                        };
                        self.scene
                            .place(node, grid_row.clone(), grid_column, span)?;
                        if !span {
                            aligned.push(node);
                        }
                        self.candidate_nodes.push((i, node));
                        cells.push(node);
                    }
                }
                self.scene.add_table_row(aligned);
                columns = columns.max(column);
            }
        }
        Ok((cells, columns))
    }
}

/// 填充写法 → 画法：颜色交给 `color` 解析，图片从主题素材取（没有就不画；SVG 不管 `scale`，它的单位就是点）。
pub(in crate::renderer) fn resolve_fill(
    theme: &Theme,
    scale: f32,
    fill: &FillSpec,
    color: impl Fn(&ColorSpec) -> Color,
) -> Option<Fill> {
    let stops = |stops: &[StopSpec]| -> Vec<(Color, f32)> {
        let last = stops.len().saturating_sub(1).max(1) as f32;
        stops
            .iter()
            .enumerate()
            .map(|(i, stop)| match stop {
                StopSpec::At(spec, position) => (color(spec), *position),
                StopSpec::Even(spec) => (color(spec), i as f32 / last),
            })
            .collect()
    };
    Some(match fill.for_appearance(theme.is_dark()) {
        FillSpec::Color(spec) => Fill::Solid(color(spec)),
        FillSpec::Linear { linear, stops: s } => Fill::Linear {
            angle: *linear,
            stops: stops(s),
        },
        FillSpec::Radial { radial, stops: s } => Fill::Radial {
            center: *radial,
            stops: stops(s),
        },
        FillSpec::Image {
            image,
            slice,
            scale: image_scale,
            repeat,
        } => {
            // 平铺不写切边时整张图当中间那块铺
            let slice = match (slice, repeat) {
                (Some(edges), _) => Some(NineSlice {
                    edges: *edges,
                    repeat: slice_repeat(*repeat),
                }),
                (None, RepeatSpec::Round) => Some(NineSlice {
                    edges: [0.0; 4],
                    repeat: SliceRepeat::Round,
                }),
                (None, RepeatSpec::Stretch) => None,
            };
            match theme.svg(image) {
                Some(svg) => Fill::Svg {
                    image: svg,
                    slice,
                    px_per_unit: scale,
                },
                None => Fill::Image {
                    pixmap: theme.image(image)?,
                    slice,
                    pixels_per_px: image_scale / scale,
                },
            }
        }
        FillSpec::Adaptive { .. } => unreachable!("for_appearance resolves adaptive fills"),
    })
}

fn slice_repeat(repeat: RepeatSpec) -> SliceRepeat {
    match repeat {
        RepeatSpec::Stretch => SliceRepeat::Stretch,
        RepeatSpec::Round => SliceRepeat::Round,
    }
}

/// 将玻璃不透明度百分比换算为通透且可读的 alpha（`35%..=92%` -> `89..=236`，对齐 `GLASS_ALPHA_MAX`）。
pub(in crate::renderer) fn glass_tint_alpha(opacity_pct: u8) -> u8 {
    let pct = u16::from(opacity_pct.clamp(35, 92));
    (((pct * 255 + 50) / 100) as u8).min(crate::theme::GLASS_ALPHA_MAX)
}

/// 将纯 Alpha 面板不透明度百分比换算为 alpha（`40%..=100%` -> `102..=255`）。
pub(in crate::renderer) fn panel_surface_alpha(opacity_pct: u8) -> u8 {
    let pct = u16::from(opacity_pct.clamp(40, 100));
    ((pct * 255 + 50) / 100) as u8
}

pub(in crate::renderer) fn apply_glass_tint_alpha(fill: Fill, alpha: u8) -> Fill {
    match fill {
        Fill::Solid(mut c) => {
            c.a = alpha;
            Fill::Solid(c)
        }
        Fill::Linear { angle, mut stops } => {
            for (c, _) in &mut stops {
                c.a = alpha;
            }
            Fill::Linear { angle, stops }
        }
        Fill::Radial { center, mut stops } => {
            for (c, _) in &mut stops {
                c.a = alpha;
            }
            Fill::Radial { center, stops }
        }
        other => other,
    }
}
