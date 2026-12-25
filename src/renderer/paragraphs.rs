use grafo::cosmic_text::{Buffer, Ellipsize, EllipsizeHeightLimit, FontSystem, LineEnding};
use std::borrow::Cow;

pub(super) fn normalize(text: &str) -> Cow<'_, str> {
    // Cosmic Text expects a single paragraph direction per CR/LF-delimited line.
    const BREAKS: [char; 6] = [
        '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
    ];
    if text.contains(BREAKS) {
        Cow::Owned(text.replace(BREAKS, "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

// Cosmic Text applies its height limit independently to each paragraph.
// Only the last visible paragraph may need a shorter layout.
pub(super) fn fit_ellipsis(buffer: &mut Buffer, fonts: &mut FontSystem, height: f32) {
    if buffer.lines.len() < 2 {
        return;
    }
    let metrics = buffer.metrics();
    let mut remaining = ((height / metrics.line_height) as usize).max(1);
    for index in 0..buffer.lines.len() {
        let Some(layout) = buffer.lines[index].layout_opt() else {
            break;
        };
        let count = layout.len();
        if count < remaining {
            remaining -= count;
            continue;
        }
        if count == remaining && index + 1 == buffer.lines.len() {
            break;
        }
        buffer.lines.truncate(index + 1);
        let width = buffer.size().0;
        let wrap = buffer.wrap();
        let tab_width = buffer.tab_width();
        let hinting = buffer.hinting();
        let line = &mut buffer.lines[index];
        if count == remaining {
            // The next paragraph is hidden even when this one fits exactly.
            let text = format!("{}\u{2026}", line.text().trim_end());
            line.set_text(text, LineEnding::None, line.attrs_list().clone());
        } else {
            line.reset_layout();
        }
        line.layout(
            fonts,
            metrics.font_size,
            width,
            wrap,
            Ellipsize::End(EllipsizeHeightLimit::Lines(remaining)),
            None,
            tab_width,
            hinting,
        );
        break;
    }
}
