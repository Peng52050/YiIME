//! 通用纵向可拖拽排序列表（`WCL.1` / `WCL.7`）：复用 `bamboo-slip` 原生 `DragPhase` + `drag_2d`，并附 `↑`/`↓` 键盘兜底。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, NodeId, Rect, Size,
    Style,
};
use bamboo_slip::{BoxPaint, Button, DragPhase, Fill, Interact, RenderError, Ui, Visual};

use crate::message::Message;
use crate::view::Page;

/// 渲染等高可拖拽列表；`on_drag(target_idx, phase)` 在 `Start`/`Move`/`End` 时回调，
/// `on_step(index, delta)` 为右侧 `↑`/`↓` 兜底按钮回调。
#[allow(dead_code)]
pub fn reorder_list<F, G>(
    ui: &mut Ui<Message>,
    page: &Page,
    key_prefix: &'static str,
    labels: &[&str],
    on_drag: F,
    on_step: G,
) -> Result<NodeId, RenderError>
where
    F: Fn(usize, DragPhase) -> Option<Message> + 'static,
    G: Fn(usize, isize) -> Message,
{
    let theme = &page.theme;
    let count = labels.len();
    let mut rows = Vec::with_capacity(count);
    for (idx, label) in labels.iter().enumerate() {
        let up = Button::new("↑").disabled(idx == 0).build(
            ui,
            theme,
            (key_prefix, idx * 2),
            on_step(idx, -1),
        )?;
        let down = Button::new("↓").disabled(idx + 1 >= count).build(
            ui,
            theme,
            (key_prefix, idx * 2 + 1),
            on_step(idx, 1),
        )?;
        let text = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: format!("{}. {}", idx + 1, label),
                style: theme.text(13.0, 500, theme.colors.text),
            },
            &[],
        )?;
        let btns = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(4.0),
                ..Style::default()
            },
            Visual::Group,
            &[up, down],
        )?;
        let row = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                justify_content: JustifyContent::SPACE_BETWEEN,
                min_size: Size {
                    width: bamboo_slip::taffy::LengthPercentageAuto::length(0.0),
                    height: bamboo_slip::taffy::LengthPercentageAuto::length(page.px(36.0)),
                },
                padding: Rect {
                    left: LengthPercentage::length(page.px(10.0)),
                    right: LengthPercentage::length(page.px(8.0)),
                    top: LengthPercentage::length(page.px(4.0)),
                    bottom: LengthPercentage::length(page.px(4.0)),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(theme.colors.surface)),
                border: Some((page.px(1.0).max(1.0), theme.colors.line)),
                radius: page.px(8.0),
            }),
            &[text, btns],
        )?;
        rows.push(row);
    }
    let container = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(6.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &rows,
    )?;
    if count > 1 {
        let drag_key = ui.key(("reorder-list", key_prefix));
        ui.interact(
            container,
            drag_key,
            Interact::new().on_drag_2d(move |_fx, fy, phase| {
                let target =
                    ((fy.clamp(0.0, 0.9999) * count as f32).floor() as usize).min(count - 1);
                on_drag(target, phase)
            }),
        );
    }
    Ok(container)
}
