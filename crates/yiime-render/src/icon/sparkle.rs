//! 候选高亮胶囊右上角的四角星点睛（复刻 `zhiyi/images/sparkle.svg` 轮廓，颜色自动跟随主题）。

use bamboo_slip::tiny_skia::{BlendMode, PathBuilder};

use bamboo_slip::{Canvas, Color, Icon};

#[derive(Debug)]
pub(super) struct Sparkle;

impl Icon for Sparkle {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let s = size / 16.0;
        let mut pb = PathBuilder::new();
        pb.move_to(x + 8.0 * s, y + 1.2 * s);
        pb.cubic_to(
            x + 8.5 * s,
            y + 5.4 * s,
            x + 10.6 * s,
            y + 7.5 * s,
            x + 14.8 * s,
            y + 8.0 * s,
        );
        pb.cubic_to(
            x + 10.6 * s,
            y + 8.5 * s,
            x + 8.5 * s,
            y + 10.6 * s,
            x + 8.0 * s,
            y + 14.8 * s,
        );
        pb.cubic_to(
            x + 7.5 * s,
            y + 10.6 * s,
            x + 5.4 * s,
            y + 8.5 * s,
            x + 1.2 * s,
            y + 8.0 * s,
        );
        pb.cubic_to(
            x + 5.4 * s,
            y + 7.5 * s,
            x + 7.5 * s,
            y + 5.4 * s,
            x + 8.0 * s,
            y + 1.2 * s,
        );
        pb.close();
        if let Some(path) = pb.finish() {
            canvas.fill_path(&path, color, BlendMode::SourceOver);
        }
    }
}
