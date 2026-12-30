use ratatui::layout::{Constraint::*, Flex, Layout, Rect};
pub const WIDE: u16 = 120;
pub const MIN: (u16, u16) = (60, 16);

pub struct Regions {
    pub top: Rect,
    pub side: Rect,
    pub strip: Rect,
    pub main: Rect,
    pub bottom: Rect,
}
impl Regions {
    pub fn split(area: Rect, collapsed: bool) -> Self {
        let width = match area.width {
            0..90 => 0,
            90..120 => 4,
            _ if collapsed => 4,
            _ => 28,
        };
        let [top, strip, body, bottom] =
            Layout::vertical([Length(1), Length(u16::from(width == 0)), Min(1), Length(1)])
                .areas(area);
        let [side, main] = Layout::horizontal([Length(width), Min(1)]).areas(body);
        Self {
            top,
            strip,
            side,
            main,
            bottom,
        }
    }
}
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let [base] = Layout::vertical([Length(h.min(area.height.saturating_sub(2)))])
        .flex(Flex::Center)
        .areas(area);
    let [result] = Layout::horizontal([Length(w.min(80).min(area.width.saturating_sub(4)))])
        .flex(Flex::Center)
        .areas(base);
    result
}
pub fn window(selected: usize, len: usize, height: u16) -> std::ops::Range<usize> {
    let size = usize::from(height);
    let start = selected
        .saturating_sub(size / 2)
        .min(len.saturating_sub(size));
    start..(start + size).min(len)
}
pub fn rows(area: Rect, count: usize) -> std::rc::Rc<[Rect]> {
    Layout::vertical(std::iter::repeat_n(Length(1), count).chain([Min(0)])).split(area)
}
