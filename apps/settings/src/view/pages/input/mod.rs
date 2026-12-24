//! 「输入」页：顶部三子标签「音码类 / 形码类 / 辅码类」，各模块严格 `<= 600` 行（`WBA.1`）。

mod aux_code;
mod dict_semi;
mod phonetic;
mod phonetic_spelling;
mod shape;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, Segmented, Ui};

use crate::message::{InputTab, Message};
use crate::view::Page;

pub fn input(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    input_for_tab(ui, page, page.settings.input_tab)
}

pub fn input_for_tab(
    ui: &mut Ui<Message>,
    page: &Page,
    tab: InputTab,
) -> Result<Vec<NodeId>, RenderError> {
    let labels = InputTab::ALL.map(InputTab::label);
    let selected = InputTab::ALL.iter().position(|&t| t == tab).unwrap_or(0);
    let switcher =
        Segmented::new(&labels, selected).build(ui, &page.theme, "input-tab", |index| {
            Message::InputTab(InputTab::ALL[index])
        })?;
    let key = ui.key(match tab {
        InputTab::Phonetic => "input-tab-phonetic",
        InputTab::Shape => "input-tab-shape",
        InputTab::Aux => "input-tab-aux",
    });
    let body = ui.region(key, |ui| match tab {
        InputTab::Phonetic => {
            let (mut out, current) = phonetic::render(ui, page)?;
            out.extend(dict_semi::render(ui, page, &current)?);
            out.extend(phonetic_spelling::render(ui, page)?);
            Ok(out)
        }
        InputTab::Shape => shape::render(ui, page),
        InputTab::Aux => aux_code::render(ui, page),
    })?;
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(switcher);
    out.extend(body);
    Ok(out)
}
