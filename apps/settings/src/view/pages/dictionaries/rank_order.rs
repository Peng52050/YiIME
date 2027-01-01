//! 词库中心 4 槽权威排序调节卡片（`WCL.1`）：支持拖拽与 `↑`/`↓` 调整并一键恢复默认。

use std::cell::Cell;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, DragPhase, RenderError, SettingRow, Ui, group};
use yiime_core::{DEFAULT_TOP_RANK_ORDER, TopRankLayer};
use yiime_platform::DictionariesConfig;

use crate::i18n::tr;
use crate::message::Message;
use crate::view::Page;
use crate::view::cq::reorder_list;

fn layer_label(layer: TopRankLayer) -> &'static str {
    match layer {
        TopRankLayer::T1Global => tr("dictionaries.rank_layer_global_shortcode"),
        TopRankLayer::T2SchemeSingle => tr("dictionaries.rank_layer_scheme_single_shortcode"),
        TopRankLayer::CustomPhrase => tr("dictionaries.rank_layer_custom_phrase_top"),
        TopRankLayer::TtlPin => "TtlPin (30m)",
    }
}

fn to_keys(order: [TopRankLayer; 4]) -> Vec<String> {
    order.iter().map(|l| l.key().to_owned()).collect()
}

fn moved(order: [TopRankLayer; 4], from: usize, to: usize) -> Vec<String> {
    let mut next = order.to_vec();
    if from < next.len() && to < next.len() && from != to {
        let item = next.remove(from);
        next.insert(to, item);
    }
    next.into_iter().map(|l| l.key().to_owned()).collect()
}

pub(super) fn render_card(
    ui: &mut Ui<Message>,
    page: &Page,
    config: &DictionariesConfig,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let current = TopRankLayer::normalize_order(&config.top_rank_order);
    let labels = [
        layer_label(current[0]),
        layer_label(current[1]),
        layer_label(current[2]),
        layer_label(current[3]),
    ];
    let list = reorder_list(
        ui,
        page,
        "top-rank-order",
        &labels,
        move |target, phase| {
            thread_local! {
                static DRAG_FROM: Cell<Option<usize>> = const { Cell::new(None) };
            }
            match phase {
                DragPhase::Start => {
                    DRAG_FROM.with(|c| c.set(Some(target)));
                    None
                }
                DragPhase::Move => None,
                DragPhase::End => {
                    let from = DRAG_FROM.with(|c| c.take())?;
                    if from == target {
                        return None;
                    }
                    Some(Message::SetList(
                        "dictionaries",
                        "top_rank_order",
                        moved(current, from, target),
                    ))
                }
            }
        },
        move |idx, delta| {
            let target = (idx as isize + delta).clamp(0, 3) as usize;
            Message::SetList(
                "dictionaries",
                "top_rank_order",
                moved(current, idx, target),
            )
        },
    )?;
    let reset = Button::new("Reset")
        .disabled(current == DEFAULT_TOP_RANK_ORDER)
        .build(
            ui,
            theme,
            "top-rank-order-reset",
            Message::SetList(
                "dictionaries",
                "top_rank_order",
                to_keys(DEFAULT_TOP_RANK_ORDER),
            ),
        )?;
    let header = SettingRow::new("T1 >= T2 >= CustomPhrase >= TtlPin")
        .control(reset)
        .build(ui, theme)?;
    group(ui, theme, &[header, list])
}
