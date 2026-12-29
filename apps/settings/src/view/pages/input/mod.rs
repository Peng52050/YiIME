//! 「输入」页：顶部常驻「当前方案」总览卡 + 四正交子标签「音码类 / 定长类 / 顶功类 / 辅码类」（`WBC.10`）。

mod aux_code;
mod dict_semi;
mod ding_shape;
mod fixed_shape;
mod overview;
mod phonetic;
mod phonetic_spelling;
mod reverse_panel;
mod scheme_workbench;

pub(crate) use overview::active_code_mode_badge;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Look, RenderError, Segmented, Ui};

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
    let switcher = if page.theme.look == Look::Fluent {
        crate::view::content::underline_tabs(ui, page, "input-tab", &labels, selected, |index| {
            Message::InputTab(InputTab::ALL[index])
        })?
    } else {
        Segmented::new(&labels, selected).build(ui, &page.theme, "input-tab", |index| {
            Message::InputTab(InputTab::ALL[index])
        })?
    };
    let key = ui.key(match tab {
        InputTab::Phonetic => "input-tab-phonetic",
        InputTab::Fixed => "input-tab-fixed",
        InputTab::Ding => "input-tab-ding",
        InputTab::Aux => "input-tab-aux",
        InputTab::Manage => "input-tab-manage",
    });
    let body = ui.region(key, |ui| match tab {
        InputTab::Phonetic => {
            let (mut out, current) = phonetic::render(ui, page)?;
            out.extend(dict_semi::render(ui, page, &current)?);
            out.extend(phonetic_spelling::render(ui, page)?);
            Ok(out)
        }
        InputTab::Fixed => fixed_shape::render(ui, page),
        InputTab::Ding => ding_shape::render(ui, page),
        InputTab::Aux => {
            let mut out = aux_code::render(ui, page)?;
            out.extend(reverse_panel::render(ui, page)?);
            Ok(out)
        }
        InputTab::Manage => scheme_workbench::render(ui, page),
    })?;
    let mut out = overview::render(ui, page)?;
    out.push(switcher);
    out.extend(body);
    Ok(out)
}
