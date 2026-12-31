use super::*;

/// 澄青 HTML 风格右对齐动作链接（如 `选择目录 >` / `调整顺序 >`）。
#[allow(dead_code)]
pub fn action_link(
    ui: &mut Ui<Message>,
    page: &Page,
    key_id: &'static str,
    label: &str,
    on_click: Message,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let key = ui.key(("cq-link", key_id));
    let txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: format!("{label}  ›"),
            style: page.theme.text(13.0, 600, tok.link),
        },
        &[],
    )?;
    ui.interact(txt, key, Interact::new().on_click(on_click));
    Ok(txt)
}

/// 澄青 HTML 风格带柔阴影的圆角白卡（`border-radius: 13pt`、`0 3px 9px` 阴影）。
#[allow(dead_code)]
pub fn cq_card(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    trailing: Option<NodeId>,
    body: &[NodeId],
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(17.0, 700, tok.heading),
        },
        &[],
    )?;
    let header_children = match trailing {
        Some(node) => vec![heading, node],
        None => vec![heading],
    };
    let header = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &header_children,
    )?;
    let mut children = Vec::with_capacity(body.len() + 1);
    children.push(header);
    children.extend_from_slice(body);
    let card = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(24.0)),
                right: LengthPercentage::length(page.px(24.0)),
                top: LengthPercentage::length(page.px(22.0)),
                bottom: LengthPercentage::length(page.px(16.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.surface)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(13.0),
        }),
        &children,
    )?;
    ui.scene().set_effects(
        card,
        vec![Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: page.px(3.0),
            blur: page.px(9.0),
            spread: 0.0,
            color: tok.shadow,
        }],
    );
    Ok(card)
}
