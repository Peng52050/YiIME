//! 系统绘制退路（`[general] renderer = "system"`）：使用 AppKit 逐项测量与绘制顶部拼音行、竖排与横排候选。

use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSStrikethroughStyleAttributeName,
};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString,
};
use yiime_platform::LayoutMode;

use super::{
    CARET_WIDTH, CLOUD_FALLBACK, CandidateView, Columns, HIGHLIGHT_INSET, INDEX_GAP, Item,
    SENTENCE_GAP,
};
use crate::candidates::frame::Frame;
use crate::candidates::preedit::{Preedit, PreeditStyle};
use crate::candidates::row::{Row, Tone};

/// `NSUnderlineStyleSingle`：删除线用单线。
const STRIKE_SINGLE: isize = 1;

impl CandidateView {
    /// 画云朵，返回占用宽度（含间距）。`top` 是所在行文字的顶边，`line_height` 用来垂直居中。
    pub(super) fn draw_cloud(&self, x: f64, top: f64, line_height: f64) -> f64 {
        let cloud = &self.ivars().cloud;
        if cloud.is_symbol() {
            cloud.draw(x, top + (line_height - cloud.width()) / 2.0);
        } else {
            let theme = self.theme();
            let size = self.measure(CLOUD_FALLBACK, &theme.annotation_font);
            self.draw_text(
                CLOUD_FALLBACK,
                &theme.annotation_font,
                &theme.cloud_color,
                top + (line_height - size.height) / 2.0,
                x,
            );
        }
        self.cloud_width()
    }

    pub(super) fn columns(&self, rows: &[Row]) -> Columns {
        let theme = self.theme();
        let mut columns = Columns {
            index_width: 0.0,
            text_width: 0.0,
            annotation_width: 0.0,
            row_height: 0.0,
        };
        for row in rows {
            let index = self.measure(&row.index, &theme.index_font);
            let mut text = self.measure(&row.text, &theme.text_font);
            if row.cloud {
                text.width += self.cloud_width();
            }
            let annotation: f64 = row
                .annotation
                .iter()
                .map(|(s, _)| self.measure(s, &theme.annotation_font).width)
                .sum();
            columns.index_width = columns.index_width.max(index.width);
            columns.text_width = columns.text_width.max(text.width);
            columns.annotation_width = columns.annotation_width.max(annotation);
            columns.row_height = columns
                .row_height
                .max(text.height + theme.row_padding * 2.0);
        }
        columns
    }

    /// 横排各项的尺寸与统一行高。
    pub(super) fn items(&self, rows: &[Row]) -> (Vec<Item>, f64) {
        let theme = self.theme();
        let mut row_height: f64 = 0.0;
        let items = rows
            .iter()
            .map(|row| {
                let index = self.measure(&row.index, &theme.index_font);
                let mut text = self.measure(&row.text, &theme.text_font);
                if row.cloud {
                    text.width += self.cloud_width();
                }
                row_height = row_height.max(text.height + theme.row_padding * 2.0);
                Item {
                    index_width: index.width,
                    text_width: text.width,
                }
            })
            .collect();
        (items, row_height)
    }

    pub(super) fn draw(&self) {
        let theme = self.theme();
        let frame = self.ivars().frame.borrow();
        let bounds = self.bounds();

        // 背景
        theme.background.set();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            bounds,
            theme.corner_radius,
            theme.corner_radius,
        )
        .fill();

        let mut y = theme.padding;
        y += self.draw_top_line(&frame, y);
        match self.ivars().layout.get() {
            LayoutMode::Vertical => self.draw_vertical(&frame, y, bounds),
            LayoutMode::Horizontal if frame.columns > 0 => self.draw_matrix(&frame, y, bounds),
            LayoutMode::Horizontal => self.draw_horizontal(&frame, y, bounds),
        }
    }

    /// 顶部拼音行：各段按样式画、我们自己画光标（不依赖应用画插入点）、右侧整句补全。返回占用高度。
    fn draw_top_line(&self, frame: &Frame, y: f64) -> f64 {
        if !frame.has_top_line() {
            return 0.0;
        }
        let theme = self.theme();
        let line_height = self.measure("x", &theme.annotation_font).height;
        let top = y + theme.row_padding;
        let mut x = theme.padding;
        if let Some(preedit) = &frame.preedit {
            x += self.draw_preedit(preedit, x, top, line_height);
            if frame.trailing().is_some() {
                x += SENTENCE_GAP;
            }
        }
        // 整句补全：云朵 + 句子，颜色与本地候选区分；临时状态灰字、不带云朵
        if let Some((text, cloud)) = frame.trailing() {
            let color = if cloud {
                x += self.draw_cloud(x, top, line_height);
                &theme.cloud_color
            } else {
                &theme.gloss_color
            };
            self.draw_text(text, &theme.annotation_font, color, top, x);
        }
        line_height + theme.row_padding * 2.0
    }

    /// 画拼音行的各段与光标，返回占用宽度（含光标）。
    fn draw_preedit(&self, preedit: &Preedit, x: f64, top: f64, line_height: f64) -> f64 {
        let theme = self.theme();
        let mut cursor_x = x;
        for segment in &preedit.segments {
            let (color, strike) = match segment.style {
                PreeditStyle::Typed => (&theme.gloss_color, false),
                PreeditStyle::Rest => (&theme.pos_color, false),
                PreeditStyle::Struck => (&theme.pos_color, true),
            };
            let string = self.attributed(&segment.text, &theme.annotation_font, color, strike);
            string.drawAtPoint(NSPoint::new(cursor_x, top));
            cursor_x += string.size().width;
        }
        let caret_x = x + self
            .measure(&preedit.before_cursor(), &theme.annotation_font)
            .width;
        theme.text_color.set();
        NSBezierPath::fillRect(NSRect::new(
            NSPoint::new(caret_x, top),
            NSSize::new(CARET_WIDTH, line_height),
        ));
        cursor_x - x + CARET_WIDTH
    }

    fn draw_vertical(&self, frame: &Frame, mut y: f64, bounds: NSRect) {
        let theme = self.theme();
        let columns = self.columns(&frame.rows);
        let text_x = theme.padding + columns.index_width + theme.column_gap;
        let annotation_x = text_x + columns.text_width + theme.column_gap;
        let count = frame.rows.len();
        for step in 0..count {
            let i = if frame.reversed {
                count - 1 - step
            } else {
                step
            };
            let row = &frame.rows[i];
            if i == frame.highlighted {
                let rect = NSRect::new(
                    NSPoint::new(theme.padding / 2.0, y),
                    NSSize::new(bounds.size.width - theme.padding, columns.row_height),
                );
                self.fill_highlight(rect);
            }
            // 各列底部对齐到候选词基线附近：小字往下挪一点
            let text_size = self.measure(&row.text, &theme.text_font);
            let baseline = y + theme.row_padding;
            let small_offset = self.small_offset(text_size.height);
            self.draw_text(
                &row.index,
                &theme.index_font,
                &theme.index_color,
                baseline + small_offset,
                theme.padding,
            );
            self.draw_word(row, text_x, baseline, text_size.height);
            let mut x = annotation_x;
            for (segment, tone) in &row.annotation {
                x += self.draw_text(
                    segment,
                    &theme.annotation_font,
                    self.tone_color(*tone),
                    baseline + small_offset,
                    x,
                );
            }
            y += columns.row_height;
        }
        if let Some(footer) = frame.footer.as_deref() {
            let size = self.measure(footer, &theme.index_font);
            self.draw_text(
                footer,
                &theme.index_font,
                &theme.index_color,
                y + theme.row_padding,
                bounds.size.width - theme.padding - size.width,
            );
        }
    }

    /// 横排：候选排成一行，高亮那个下面单独一行译文，页码在行尾。
    fn draw_horizontal(&self, frame: &Frame, y: f64, bounds: NSRect) {
        if frame.rows.is_empty() {
            return;
        }
        let theme = self.theme();
        let (items, row_height) = self.items(&frame.rows);
        let baseline = y + theme.row_padding;
        let mut x = theme.padding + HIGHLIGHT_INSET;
        for (i, (row, item)) in frame.rows.iter().zip(&items).enumerate() {
            let item_width = item.index_width + INDEX_GAP + item.text_width;
            if i == frame.highlighted {
                let rect = NSRect::new(
                    NSPoint::new(x - HIGHLIGHT_INSET, y),
                    NSSize::new(item_width + HIGHLIGHT_INSET * 2.0, row_height),
                );
                self.fill_highlight(rect);
            }
            let text_size = self.measure(&row.text, &theme.text_font);
            self.draw_text(
                &row.index,
                &theme.index_font,
                &theme.index_color,
                baseline + self.small_offset(text_size.height),
                x,
            );
            self.draw_word(
                row,
                x + item.index_width + INDEX_GAP,
                baseline,
                text_size.height,
            );
            x += item_width + theme.column_gap;
        }
        if let Some(footer) = frame.footer.as_deref() {
            let size = self.measure(footer, &theme.index_font);
            let text_height = self.measure("x", &theme.text_font).height;
            self.draw_text(
                footer,
                &theme.index_font,
                &theme.index_color,
                baseline + self.small_offset(text_height),
                bounds.size.width - theme.padding - size.width,
            );
        }
        // 高亮候选的译文
        if let Some(row) = frame.rows.get(frame.highlighted) {
            let mut x = theme.padding + HIGHLIGHT_INSET;
            let top = y + row_height + theme.row_padding / 2.0;
            for (segment, tone) in &row.annotation {
                x += self.draw_text(
                    segment,
                    &theme.annotation_font,
                    self.tone_color(*tone),
                    top,
                    x,
                );
            }
        }
    }

    /// 候选词本体：云端词前带云朵、换颜色。
    pub(super) fn draw_word(&self, row: &Row, x: f64, baseline: f64, text_height: f64) {
        let theme = self.theme();
        let mut word_x = x;
        if row.cloud {
            word_x += self.draw_cloud(word_x, baseline, text_height);
        }
        let color = if row.cloud {
            &theme.cloud_color
        } else {
            &theme.text_color
        };
        self.draw_text(&row.text, &theme.text_font, color, baseline, word_x);
    }

    pub(super) fn fill_highlight(&self, rect: NSRect) {
        let theme = self.theme();
        theme.highlight.set();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            rect,
            theme.corner_radius / 2.0,
            theme.corner_radius / 2.0,
        )
        .fill();
    }

    /// 小字相对候选词往下挪多少，让两者底部对齐。
    pub(super) fn small_offset(&self, text_height: f64) -> f64 {
        (text_height - self.measure("x", &self.theme().annotation_font).height).max(0.0)
    }

    pub(super) fn tone_color(&self, tone: Tone) -> &NSColor {
        match tone {
            Tone::Gloss => &self.theme().gloss_color,
            Tone::Fresh => &self.theme().fresh_color,
            Tone::Faint | Tone::Pos | Tone::Separator => &self.theme().pos_color,
        }
    }

    /// 画一段文字，返回它的宽度。参数顺序是 (顶边 y, 左边 x)，与画图时「先定行再定列」的习惯一致。
    pub(super) fn draw_text(
        &self,
        text: &str,
        font: &NSFont,
        color: &NSColor,
        y: f64,
        x: f64,
    ) -> f64 {
        let string = self.attributed(text, font, color, false);
        string.drawAtPoint(NSPoint::new(x, y));
        string.size().width
    }

    pub(super) fn measure(&self, text: &str, font: &NSFont) -> NSSize {
        self.attributed(text, font, &self.theme().text_color, false)
            .size()
    }

    fn attributed(
        &self,
        text: &str,
        font: &NSFont,
        color: &NSColor,
        strike: bool,
    ) -> Retained<NSAttributedString> {
        let strike_style = NSNumber::new_isize(STRIKE_SINGLE);
        // SAFETY: 只读 AppKit 导出的属性名常量
        let (keys, objects): (Vec<&NSString>, Vec<&AnyObject>) = unsafe {
            if strike {
                (
                    vec![
                        NSFontAttributeName,
                        NSForegroundColorAttributeName,
                        NSStrikethroughStyleAttributeName,
                    ],
                    vec![font, color, &strike_style],
                )
            } else {
                (
                    vec![NSFontAttributeName, NSForegroundColorAttributeName],
                    vec![font, color],
                )
            }
        };
        let attributes = NSDictionary::from_slices(&keys, &objects);
        unsafe { NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes) }
    }
}
