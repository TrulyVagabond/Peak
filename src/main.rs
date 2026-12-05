use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};

use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::Rect,
    prelude::{Buffer, Widget},
    style::{Color, Style, Styled},
    widgets::{
        Block,
        BorderType::{self, Rounded},
        Borders, Clear, Paragraph,
    },
};

use std::fs;
use std::io;

#[derive(PartialEq, Clone, Copy)]
enum AppMode {
    Freestyle,
    Widgets,
}

#[derive(PartialEq)]
enum MenuState {
    Closed,
    Choose,
    Palette,
}

#[derive(Clone)]
enum BorderKind {
    Sharp,
    Rounded,
    Thick,
    Double,
}

#[derive(Clone)]
enum WidgetKind {
    Box { border: BorderKind },
    Button { border: Option<BorderKind> },
}

struct PaletteEntry {
    label: &'static str,
    kind: WidgetKind,
}

const PALETTE: &[PaletteEntry] = &[
    PaletteEntry {
        label: "Box Sharp",
        kind: WidgetKind::Box {
            border: BorderKind::Sharp,
        },
    },
    PaletteEntry {
        label: "Box Rounded",
        kind: WidgetKind::Box {
            border: BorderKind::Rounded,
        },
    },
    PaletteEntry {
        label: "Box Thick",
        kind: WidgetKind::Box {
            border: BorderKind::Thick,
        },
    },
    PaletteEntry {
        label: "Box Double",
        kind: WidgetKind::Box {
            border: BorderKind::Double,
        },
    },
    PaletteEntry {
        label: "Button Solid",
        kind: WidgetKind::Button { border: None },
    },
    PaletteEntry {
        label: "Button Sharp",
        kind: WidgetKind::Button {
            border: Some(BorderKind::Sharp),
        },
    },
    PaletteEntry {
        label: "Button Rounded",
        kind: WidgetKind::Button {
            border: Some(BorderKind::Rounded),
        },
    },
    PaletteEntry {
        label: "Button Double",
        kind: WidgetKind::Button {
            border: Some(BorderKind::Double),
        },
    },
];

#[derive(Clone)]
struct PlacedWidget {
    kind: WidgetKind,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    color: (u8, u8, u8),
}

#[derive(Clone, Copy)]
enum MenuRow {
    Header(&'static str),
    Entry(usize),
}

#[derive(PartialEq)]
enum FreestyleModes {
    Freehand,
    Rectangle,
    Square,
    Eraser,
}

struct PanicProof;

impl Drop for PanicProof {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            crossterm::cursor::Show
        );
    }
}

const SWATCH_COLORS: [(u8, u8, u8); 15] = [
    (255, 255, 255),
    (0, 0, 0),
    (255, 0, 0),
    (0, 255, 0),
    (0, 0, 255),
    (255, 255, 0),
    (0, 255, 255),
    (255, 0, 255),
    (192, 192, 192),
    (128, 128, 128),
    (64, 64, 64),
    (255, 128, 0),
    (255, 105, 180),
    (128, 0, 128),
    (0, 128, 128),
];

const SAVE_FILE: &str = "PeakTUI_History_Colors.txt";

struct TerminalCanvas<'a> {
    pixels: &'a [Pixels],
    mode: &'a FreestyleModes,
    ghost_pixels: &'a [(u16, u16)],
    hide_right_border: bool,
}

impl<'a> Widget for TerminalCanvas<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let mode_name = match self.mode {
            FreestyleModes::Freehand => "Freehand",
            FreestyleModes::Rectangle => "Rectangle",
            FreestyleModes::Eraser => "Eraser",
            FreestyleModes::Square => "Square",
        };

        let borders = if self.hide_right_border {
            Borders::TOP | Borders::BOTTOM | Borders::LEFT
        } else {
            Borders::ALL
        };

        let title = format!(" PeakTUI - {} Mode (press 'q' to ragequit) ", mode_name);

        Block::default()
            .borders(borders)
            .title(title.as_str())
            .set_style(Color::Rgb(255, 100, 100))
            .render(area, buf);

        for pixel in self.pixels {
            if pixel.x > area.left()
                && pixel.x < area.right() - 1
                && pixel.y > area.top()
                && pixel.y < area.bottom() - 1
            {
                buf[(pixel.x, pixel.y)]
                    .set_symbol("█")
                    .set_style(Style::default().fg(Color::Rgb(
                        pixel.color.0,
                        pixel.color.1,
                        pixel.color.2,
                    )));
            }
        }

        for &(x, y) in self.ghost_pixels {
            if x > area.left() && x < area.right() - 1 && y > area.top() && y < area.bottom() - 1 {
                buf[(x, y)]
                    .set_symbol("░")
                    .set_style(Style::default().fg(Color::DarkGray));
            }
        }
    }
}

fn palette_menu_rows() -> Vec<MenuRow> {
    vec![
        MenuRow::Header("Boxes"),
        MenuRow::Entry(0),
        MenuRow::Entry(1),
        MenuRow::Entry(2),
        MenuRow::Entry(3),
        MenuRow::Header("Buttons"),
        MenuRow::Entry(4),
        MenuRow::Entry(5),
        MenuRow::Entry(6),
        MenuRow::Entry(7),
    ]
}

#[derive(Clone)]
struct Pixels {
    x: u16,
    y: u16,
    color: (u8, u8, u8),
}

struct SidebarLayout {
    current_strip: Rect,
    red_slider: Rect,
    green_slider: Rect,
    blue_slider: Rect,
    swatches: Rect,
    history: Rect,
    code_input: Rect,
}

fn sidebar_layout(sidebar_area: Rect) -> SidebarLayout {
    let current_color_strip = Rect::new(
        sidebar_area.x + 18,
        sidebar_area.y + 2,
        sidebar_area.width - 21,
        1,
    );
    let red_slider_strip = Rect::new(
        sidebar_area.x + 12,
        sidebar_area.y + 6,
        sidebar_area.width - 15,
        1,
    );
    let green_slider_strip = Rect::new(
        sidebar_area.x + 12,
        sidebar_area.y + 7,
        sidebar_area.width - 15,
        1,
    );
    let blue_slider_strip = Rect::new(
        sidebar_area.x + 12,
        sidebar_area.y + 8,
        sidebar_area.width - 15,
        1,
    );
    let swatches_area = Rect::new(
        sidebar_area.x + 2,
        sidebar_area.y + 12,
        sidebar_area.width - 2,
        1,
    );
    let history_area = Rect::new(
        sidebar_area.x + 2,
        sidebar_area.y + 16,
        sidebar_area.width - 2,
        8,
    );
    let code_input_box = Rect::new(
        sidebar_area.x + 2,
        sidebar_area.y + 27,
        sidebar_area.width - 4,
        sidebar_area.height.saturating_sub(28),
    );
    SidebarLayout {
        current_strip: current_color_strip,
        red_slider: red_slider_strip,
        green_slider: green_slider_strip,
        blue_slider: blue_slider_strip,
        swatches: swatches_area,
        history: history_area,
        code_input: code_input_box,
    }
}

fn rectangle_pixels(start: (u16, u16), end: (u16, u16)) -> Vec<(u16, u16)> {
    let mut dots: Vec<(u16, u16)> = Vec::new();
    let (start_x, start_y) = start;
    let (end_x, end_y) = end;

    let min_x = start_x.min(end_x);
    let max_x = start_x.max(end_x);
    let min_y = start_y.min(end_y);
    let max_y = start_y.max(end_y);

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            dots.push((x, y));
        }
    }

    dots
}

fn paint_cell(buf: &mut Buffer, bounds: Rect, x: u16, y: u16, ch: char, fg: Color, bg: Color) {
    if x < bounds.x || y < bounds.y || x >= bounds.x + bounds.width || y >= bounds.y + bounds.height
    {
        return;
    }
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_char(ch);
        cell.set_fg(fg);
        cell.set_bg(bg);
    }
}

fn shade(color: (u8, u8, u8), dim: bool) -> (u8, u8, u8) {
    if dim {
        (color.0 / 2, color.1 / 2, color.2 / 2)
    } else {
        color
    }
}

fn border_glyphs(border: &BorderKind) -> (char, char, char, char, char, char) {
    match border {
        BorderKind::Sharp => ('┌', '┐', '└', '┘', '─', '│'),
        BorderKind::Rounded => ('╭', '╮', '╰', '╯', '─', '│'),
        BorderKind::Double => ('╔', '╗', '╚', '╝', '═', '║'),
        BorderKind::Thick => ('┏', '┓', '┗', '┛', '━', '┃'),
    }
}

fn draw_border(
    buf: &mut Buffer,
    bounds: Rect,
    area: Rect,
    border: &BorderKind,
    color: (u8, u8, u8),
    dim: bool,
) {
    let (tl, tr, bl, br, horiz, vert) = border_glyphs(border);
    let (cr, cg, cb) = shade(color, dim);
    let fg = Color::Rgb(cr, cg, cb);

    let right = area.x + area.width.saturating_sub(1);
    let bottom = area.y + area.height.saturating_sub(1);

    if area.width >= 2 && area.height >= 2 {
        paint_cell(buf, bounds, area.x, area.y, tl, fg, Color::Reset);
        paint_cell(buf, bounds, right, area.y, tr, fg, Color::Reset);
        paint_cell(buf, bounds, area.x, bottom, bl, fg, Color::Reset);
        paint_cell(buf, bounds, right, bottom, br, fg, Color::Reset);

        for x in (area.x + 1)..right {
            paint_cell(buf, bounds, x, area.y, horiz, fg, Color::Reset);
            paint_cell(buf, bounds, x, bottom, horiz, fg, Color::Reset);
        }

        for y in (area.y + 1)..bottom {
            paint_cell(buf, bounds, area.x, y, vert, fg, Color::Reset);
            paint_cell(buf, bounds, right, y, vert, fg, Color::Reset);
        }
    } else if area.width == 1 && area.height == 1 {
        paint_cell(buf, bounds, area.x, area.y, tl, fg, Color::Reset);
    } else if area.width == 1 {
        for y in area.y..=bottom {
            paint_cell(buf, bounds, area.x, y, vert, fg, Color::Reset);
        }
    } else {
        for x in area.x..=right {
            paint_cell(buf, bounds, x, area.y, horiz, fg, Color::Reset);
        }
    }
}

fn draw_widget(
    buf: &mut Buffer,
    bounds: Rect,
    area: Rect,
    kind: &WidgetKind,
    color: (u8, u8, u8),
    dim: bool,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    match kind {
        WidgetKind::Button { border } => {
            let (cr, cg, cb) = shade(color, dim);
            let bg = Color::Rgb(cr, cg, cb);
            for y in area.y..(area.y + area.height) {
                for x in area.x..(area.x + area.width) {
                    paint_cell(buf, bounds, x, y, ' ', Color::Reset, bg);
                }
            }
            if let Some(b) = border {
                draw_border(buf, bounds, area, b, color, dim);
            }
        }
        WidgetKind::Box { border } => {
            draw_border(buf, bounds, area, border, color, dim);
        }
    }
}

const MENU_ROW_H: u16 = 4;
const PREVIEW_W: u16 = 12;

fn centered_rect(screen: Rect, wanted_w: u16, wanted_h: u16) -> Rect {
    let w = wanted_w.min(screen.width.saturating_sub(2));
    let h = wanted_h.min(screen.height.saturating_sub(2));
    let x = screen.x + (screen.width.saturating_sub(w)) / 2;
    let y = screen.y + (screen.height.saturating_sub(h)) / 2;
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn menu_area(screen: Rect, menu: &MenuState) -> Rect {
    match menu {
        MenuState::Choose => centered_rect(screen, 32, 2 * MENU_ROW_H + 2),
        MenuState::Palette => {
            let rows = palette_menu_rows().len() as u16;
            centered_rect(screen, 46, rows * MENU_ROW_H + 2)
        }
        MenuState::Closed => Rect::default(),
    }
}

fn render_menu(
    frame: &mut Frame,
    app_mode: &AppMode,
    menu: &MenuState,
    scroll: u16,
    selected: Option<usize>,
    current_color: (u8, u8, u8),
) -> Rect {
    if *menu == MenuState::Closed {
        return Rect::default();
    }
    let area = menu_area(frame.area(), menu);

    frame.render_widget(Clear, area);
    let block = match menu {
        MenuState::Choose => Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" Mode ")
            .title_bottom(" click to choose "),
        _ => Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" Widgets ")
            .title_bottom(" click = pick · Tab/Esc = back "),
    };
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 20 || inner.height < MENU_ROW_H {
        return inner;
    }
    let buf = frame.buffer_mut();

    match menu {
        MenuState::Choose => {
            let options: [(&str, AppMode); 2] = [
                ("Freestyle", AppMode::Freestyle),
                ("Widgets", AppMode::Widgets),
            ];
            for (i, (label, mode)) in options.iter().enumerate() {
                let y = inner.y + (i as u16) * MENU_ROW_H;
                let row = Rect {
                    x: inner.x + 1,
                    y,
                    width: inner.width.saturating_sub(2),
                    height: 3,
                };
                let is_current = *app_mode == *mode;
                let border_color = if is_current {
                    (0, 200, 200)
                } else {
                    (120, 120, 120)
                };
                draw_widget(
                    buf,
                    inner,
                    row,
                    &WidgetKind::Box {
                        border: BorderKind::Rounded,
                    },
                    border_color,
                    false,
                );
                let text = if is_current {
                    format!("{} (current)", label)
                } else {
                    label.to_string()
                };
                let text_w = text.chars().count() as u16;
                let tx = row.x + row.width.saturating_sub(text_w) / 2;
                let style = if is_current {
                    Style::default().fg(Color::Cyan).bold()
                } else {
                    Style::default()
                };
                buf.set_stringn(tx, row.y + 1, &text, row.width as usize, style);
            }
        }
        MenuState::Palette => {
            let rows = palette_menu_rows();
            for (i, row) in rows.iter().enumerate() {
                let unscrolled_y = inner.y + (i as u16) * MENU_ROW_H;
                if unscrolled_y < inner.y + scroll {
                    continue;
                }
                let y = unscrolled_y - scroll;
                if y + 3 > inner.y + inner.height {
                    continue;
                }
                match row {
                    MenuRow::Header(text) => {
                        buf.set_stringn(
                            inner.x + 2,
                            y + 1,
                            *text,
                            (inner.width as usize).saturating_sub(2),
                            Style::default().fg(Color::LightMagenta),
                        );
                    }
                    MenuRow::Entry(index) => {
                        let entry = &PALETTE[*index];
                        let preview = Rect {
                            x: inner.x + 2,
                            y,
                            width: PREVIEW_W,
                            height: 3,
                        };
                        draw_widget(buf, inner, preview, &entry.kind, current_color, false);
                        let is_selected = selected == Some(*index);
                        if is_selected {
                            buf.set_stringn(
                                inner.x,
                                y + 1,
                                ">",
                                1,
                                Style::default().fg(Color::Cyan).bold(),
                            );
                        }
                        let style = if is_selected {
                            Style::default().fg(Color::Cyan).bold()
                        } else {
                            Style::default()
                        };
                        let label_x = inner.x + 2 + PREVIEW_W + 2;
                        let max = (inner.x + inner.width).saturating_sub(label_x + 1) as usize;
                        buf.set_stringn(label_x, y + 1, entry.label, max, style);
                    }
                }
            }
        }
        MenuState::Closed => {}
    }
    inner
}

fn rect_from_points(ax: u16, ay: u16, bx: u16, by: u16) -> Rect {
    let x = ax.min(bx);
    let y = ay.min(by);
    Rect {
        x,
        y,
        width: ax.max(bx) - x + 1,
        height: ay.max(by) - y + 1,
    }
}

fn widget_rect_from_drag(start: (u16, u16), end: (u16, u16)) -> Rect {
    if start == end {
        Rect {
            x: start.0,
            y: start.1,
            width: 10,
            height: 3,
        }
    } else {
        rect_from_points(start.0, start.1, end.0, end.1)
    }
}

fn render_widgets(
    frame: &mut Frame,
    canvas: Rect,
    widgets: &[PlacedWidget],
    widget_start: Option<(u16, u16)>,
    widget_end: (u16, u16),
    selected: Option<usize>,
    current_color: (u8, u8, u8),
) {
    let buf = frame.buffer_mut();
    for w in widgets {
        let area = Rect {
            x: w.x,
            y: w.y,
            width: w.w,
            height: w.h,
        };
        draw_widget(buf, canvas, area, &w.kind, w.color, false);
    }
    if let (Some(start), Some(index)) = (widget_start, selected) {
        let area = widget_rect_from_drag(start, widget_end);
        draw_widget(buf, canvas, area, &PALETTE[index].kind, current_color, true);
    }
}

fn render_mode_hint(frame: &mut Frame, app_mode: &AppMode, selected: Option<usize>) {
    let screen = frame.area();
    if screen.width < 40 {
        return;
    }
    let text = match (app_mode, selected) {
        (AppMode::Freestyle, _) => " Freestyle · Tab: Widgets ".to_string(),
        (AppMode::Widgets, Some(i)) => format!(" Widgets: {} · Tab: Menu ", PALETTE[i].label),
        (AppMode::Widgets, None) => " Widgets · Tab: Pick a Widget ".to_string(),
    };
    let text_w = text.chars().count() as u16;
    let x = screen.left();
    frame.render_widget(
        Paragraph::new(text),
        Rect {
            x,
            y: screen.height.saturating_sub(1),
            width: text_w,
            height: 1,
        },
    );
}

fn menu_key(code: KeyCode, menu: &mut MenuState, scroll: &mut u16) -> bool {
    if *menu == MenuState::Closed {
        return false;
    }
    match code {
        KeyCode::Tab | KeyCode::Esc => {
            *menu = if *menu == MenuState::Palette {
                MenuState::Choose
            } else {
                MenuState::Closed
            };
            *scroll = 0;
        }
        _ => {}
    }
    true
}

fn menu_row_at(inner: Rect, scroll: u16, my: u16, row_count: u16) -> Option<u16> {
    if my < inner.y || my >= inner.y + inner.height {
        return None;
    }
    let index = (my - inner.y + scroll) / MENU_ROW_H;
    if index >= row_count {
        return None;
    }
    if index * MENU_ROW_H < scroll {
        return None;
    }
    let y = inner.y + index * MENU_ROW_H - scroll;
    if y + 3 > inner.y + inner.height {
        return None;
    }
    Some(index)
}

fn menu_pick(
    mx: u16,
    my: u16,
    menu_inner: Rect,
    app_mode: &mut AppMode,
    menu: &mut MenuState,
    scroll: &mut u16,
    selected_widget: &mut Option<usize>,
) {
    let inside_menu = mx >= menu_inner.x
        && mx < menu_inner.x + menu_inner.width
        && my >= menu_inner.y
        && my < menu_inner.y + menu_inner.height;
    if !inside_menu {
        *menu = MenuState::Closed;
        return;
    }
    let row_count: u16 = match menu {
        MenuState::Choose => 2,
        MenuState::Palette => palette_menu_rows().len() as u16,
        MenuState::Closed => return,
    };
    let index = match menu_row_at(menu_inner, *scroll, my, row_count) {
        Some(i) => i,
        None => return,
    };
    match menu {
        MenuState::Choose => {
            if index == 0 {
                *app_mode = AppMode::Freestyle;
                *menu = MenuState::Closed;
            } else if index == 1 {
                *app_mode = AppMode::Widgets;
                *menu = MenuState::Palette;
                *scroll = 0;
            }
        }
        MenuState::Palette => {
            if let MenuRow::Entry(i) = palette_menu_rows()[index as usize] {
                *selected_widget = Some(i);
                *menu = MenuState::Closed;
            }
        }
        MenuState::Closed => {}
    }
}

fn menu_max_scroll(menu: &MenuState, inner: Rect) -> u16 {
    let rows: u16 = match menu {
        MenuState::Choose => 2,
        MenuState::Palette => palette_menu_rows().len() as u16,
        MenuState::Closed => 0,
    };
    (rows * MENU_ROW_H).saturating_sub(inner.height)
}

fn square_math(start: (u16, u16), mouse: (u16, u16)) -> (u16, u16) {
    let (start_x, start_y) = start;
    let (mx, my) = mouse;
    let dx = mx as i32 - start_x as i32;
    let dy = my as i32 - start_y as i32;
    let size = dx.abs().max(dy.abs() * 2);
    let corner_x = if dx >= 0 {
        start_x as i32 + size
    } else {
        start_x as i32 - size
    };

    let corner_y = if dy >= 0 {
        start_y as i32 + size / 2
    } else {
        start_y as i32 - size / 2
    };

    (corner_x.max(0) as u16, corner_y.max(0) as u16)
}

fn slider_value(track: Rect, mx: u16) -> u8 {
    let distance = (mx.max(track.x) - track.x).min(track.width - 1);
    (distance as u32 * 255 / (track.width - 1) as u32) as u8
}

#[derive(Clone)]
struct Snapshot {
    pixels: Vec<Pixels>,
    widgets: Vec<PlacedWidget>,
}

fn history_remember(history: &mut Vec<(u8, u8, u8)>, color: (u8, u8, u8)) {
    history.retain(|&c| c != color);
    history.insert(0, color);
    if history.len() > 48 {
        history.pop();
    }
}

fn history_save(history: &[(u8, u8, u8)]) {
    let mut text = String::new();
    for &(r, g, b) in history {
        text.push_str(&format!("{},{},{}\n", r, g, b));
    }
    let _ = fs::write(SAVE_FILE, text);
}

fn history_load() -> Vec<(u8, u8, u8)> {
    let mut history = Vec::new();
    if let Ok(text) = fs::read_to_string(SAVE_FILE) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() == 3 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    parts[0].trim().parse::<u8>(),
                    parts[1].trim().parse::<u8>(),
                    parts[2].trim().parse::<u8>(),
                ) {
                    history.push((r, g, b));
                }
            }
        }
    }
    history
}

fn parse_color_code(text: &str) -> Option<(u8, u8, u8)> {
    let text = text.trim();
    if text.contains(',') {
        let parts: Vec<&str> = text.split(',').collect();
        if parts.len() == 3 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                parts[0].trim().parse::<u8>(),
                parts[1].trim().parse::<u8>(),
                parts[2].trim().parse::<u8>(),
            ) {
                return Some((r, g, b));
            }
        }
        None
    } else if let Some(hex) = text.strip_prefix('#') {
        parse_hex(hex)
    } else {
        parse_hex(text)
    }
}

fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    if hex.is_ascii() && hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return Some((r, g, b));
        }
    }
    None
}

fn main() -> Result<(), io::Error> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut drawn_pixels: Vec<Pixels> = Vec::new();
    let mut undo: Vec<Snapshot> = Vec::new();
    let mut redo: Vec<Snapshot> = Vec::new();
    let mut ghost_pixels: Vec<(u16, u16)> = Vec::new();
    let mut current_mode = FreestyleModes::Freehand;
    let mut app_mode = AppMode::Freestyle;
    let mut menu = MenuState::Closed;
    let mut menu_scroll: u16 = 0;
    let mut selected_widget: Option<usize> = None;
    let mut widget_start: Option<(u16, u16)> = None;
    let mut widget_end: (u16, u16) = (0, 0);
    let mut widgets: Vec<PlacedWidget> = Vec::new();
    let mut menu_inner = Rect::default();
    let mut sidebar_open = false;
    let mut sidebar_width: u16 = 35;
    let mut sidebar_drag = false;
    let mut history = history_load();
    let mut color_input = String::new();
    let mut typing = false;
    let mut sidebar_sliders_drag: Option<u8> = None;
    let mut mouse_pos_glow = (0u16, 0u16);
    let mut current_color: (u8, u8, u8) = (255, 255, 255);
    let mut shape_start: Option<(u16, u16)> = None;
    let _guard = PanicProof;

    loop {
        terminal.draw(|f| {
            let area = f.area();
            let canvas = TerminalCanvas {
                pixels: &drawn_pixels,
                mode: &current_mode,
                ghost_pixels: &ghost_pixels,
                hide_right_border: sidebar_open,
            };

            if sidebar_open {
                let canvas_area =
                    Rect::new(area.x, area.y, area.width - sidebar_width, area.height);
                let sidebar_area = Rect::new(
                    area.right() - sidebar_width,
                    area.y,
                    sidebar_width,
                    area.height,
                );
                f.render_widget(canvas, canvas_area);
                f.render_widget(
                    Block::default()
                        .border_type(Rounded)
                        .borders(Borders::TOP | Borders::BOTTOM | Borders::LEFT)
                        .title(" [Color Customization] ")
                        .set_style(Color::Rgb(255, 100, 100)),
                    sidebar_area,
                );
                let layout = sidebar_layout(sidebar_area);
                let current_color_strip = layout.current_strip;
                let buf = f.buffer_mut();
                let label = "[Current Color]:";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 2;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(255, 100, 100));
                }
                for current_color_x in current_color_strip.x..current_color_strip.right() {
                    for current_color_y in current_color_strip.y..current_color_strip.bottom() {
                        buf[(current_color_x, current_color_y)].set_bg(Color::Rgb(
                            current_color.0,
                            current_color.1,
                            current_color.2,
                        ));
                    }
                }
                let label = "[Sliders]";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 4;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(255, 100, 100));
                }
                let label = "[Red]:";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 6;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(255, 0, 0));
                }
                let slider_count_red = current_color.0 as u16 * layout.red_slider.width / 255;
                let red_slider = layout.red_slider;
                for red_slider_x in red_slider.x..red_slider.right() {
                    let position = red_slider_x - red_slider.x;
                    for red_slider_y in red_slider.y..red_slider.bottom() {
                        if position < slider_count_red {
                            buf[(red_slider_x, red_slider_y)].set_bg(Color::Rgb(255, 0, 0));
                        } else {
                            buf[(red_slider_x, red_slider_y)].set_bg(Color::DarkGray);
                        }
                    }
                }
                let label = "[Green]:";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 7;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(0, 255, 0));
                }
                let slider_count_green = current_color.1 as u16 * layout.green_slider.width / 255;
                let green_slider = layout.green_slider;
                for green_slider_x in green_slider.x..green_slider.right() {
                    let position = green_slider_x - green_slider.x;
                    for green_slider_y in green_slider.y..green_slider.bottom() {
                        if position < slider_count_green {
                            buf[(green_slider_x, green_slider_y)].set_bg(Color::Rgb(0, 255, 0));
                        } else {
                            buf[(green_slider_x, green_slider_y)].set_bg(Color::DarkGray);
                        }
                    }
                }
                let label = "[Blue]:";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 8;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(0, 0, 255));
                }
                let slider_count_blue = current_color.2 as u16 * layout.blue_slider.width / 255;
                let blue_slider = layout.blue_slider;
                for blue_slider_x in blue_slider.x..blue_slider.right() {
                    let position = blue_slider_x - blue_slider.x;
                    for blue_slider_y in blue_slider.y..blue_slider.bottom() {
                        if position < slider_count_blue {
                            buf[(blue_slider_x, blue_slider_y)].set_bg(Color::Rgb(0, 0, 255));
                        } else {
                            buf[(blue_slider_x, blue_slider_y)].set_bg(Color::DarkGray);
                        }
                    }
                }

                let label = "[Swatches]";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 10;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(255, 100, 100));
                }
                let swatches_area = layout.swatches;
                let slots = ((swatches_area.width + 1) / 4) as usize;
                for i in 0..slots.min(SWATCH_COLORS.len()) {
                    let color = SWATCH_COLORS[i];
                    let slot_x = swatches_area.x + (i as u16) * 4;
                    for dx in 0..3u16 {
                        buf[(slot_x + dx, swatches_area.y)]
                            .set_bg(Color::Rgb(color.0, color.1, color.2));
                    }
                }
                let label = "[History]";
                let label_x = sidebar_area.x + 2;
                let label_y = sidebar_area.y + 14;
                for (i, ch) in label.chars().enumerate() {
                    buf[(label_x + i as u16, label_y)]
                        .set_symbol(&ch.to_string())
                        .set_fg(Color::Rgb(255, 100, 100));
                }
                let history_area = layout.history;
                for (i, color) in history.iter().enumerate() {
                    let row = (i / slots) as u16;
                    let col = (i % slots) as u16;
                    let y = history_area.y + row;
                    if y >= history_area.bottom() {
                        break;
                    }
                    for dx in 0..3u16 {
                        let x = history_area.x + col * 4 + dx;
                        buf[(x, y)].set_bg(Color::Rgb(color.0, color.1, color.2));
                    }
                }
                let code_input = layout.code_input;
                if code_input.y < sidebar_area.bottom() {
                    let label = "[Color Codes]";
                    let label_x = sidebar_area.x + 2;
                    let label_y = sidebar_area.y + 25;
                    for (i, ch) in label.chars().enumerate() {
                        buf[(label_x + i as u16, label_y)]
                            .set_symbol(&ch.to_string())
                            .set_fg(Color::Rgb(255, 100, 100));
                    }
                    for x in code_input.x..code_input.right() {
                        for y in code_input.y..code_input.bottom() {
                            buf[(x, y)].set_bg(Color::Rgb(40, 40, 40));
                        }
                    }
                    let shown = if typing {
                        format!("{}_", color_input)
                    } else {
                        format!(
                            "{:02X}{:02X}{:02X}",
                            current_color.0, current_color.1, current_color.2
                        )
                    };
                    for (i, ch) in shown.chars().enumerate() {
                        let x = code_input.x + 1 + i as u16;
                        if x < code_input.right() {
                            buf[(x, code_input.y)]
                                .set_symbol(&ch.to_string())
                                .set_fg(Color::White);
                        }
                    }
                }

                let (mouse_x, _mouse_y) = mouse_pos_glow;
                let glow = mouse_x == sidebar_area.x;
                let grip_color = if glow { Color::Red } else { Color::DarkGray };
                if sidebar_area.height >= 5 {
                    let mid = sidebar_area.top() + sidebar_area.height / 2;
                    for row in (mid - 2)..=(mid + 2) {
                        buf[(sidebar_area.x, row)]
                            .set_symbol("⣿")
                            .set_style(Style::default().fg(grip_color));
                    }
                }
            } else {
                f.render_widget(canvas, area);
            }

            let canvas_bounds = if sidebar_open {
                Rect::new(
                    area.x,
                    area.y,
                    area.width.saturating_sub(sidebar_width),
                    area.height,
                )
            } else {
                area
            };
            render_widgets(
                f,
                canvas_bounds,
                &widgets,
                widget_start,
                widget_end,
                selected_widget,
                current_color,
            );
            render_mode_hint(f, &app_mode, selected_widget);
            menu_inner = render_menu(
                f,
                &app_mode,
                &menu,
                menu_scroll,
                selected_widget,
                current_color,
            );
        })?;

        if event::poll(std::time::Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key) => {
                    if typing {
                        match key.code {
                            KeyCode::Enter => {
                                if let Some(color) = parse_color_code(&color_input) {
                                    current_color = color;
                                    color_input.clear();
                                    typing = false;
                                }
                            }
                            KeyCode::Backspace => {
                                color_input.pop();
                            }
                            KeyCode::Esc => {
                                color_input.clear();
                                typing = false
                            }
                            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                                color_input.push(c)
                            }
                            _ => {}
                        }
                    } else {
                        if menu_key(key.code, &mut menu, &mut menu_scroll) {
                            continue;
                        }
                        match key.code {
                            KeyCode::Tab => {
                                widget_start = None;
                                menu = if app_mode == AppMode::Widgets {
                                    MenuState::Palette
                                } else {
                                    MenuState::Choose
                                };
                                menu_scroll = 0;
                            }
                            KeyCode::Esc => {
                                widget_start = None;
                            }
                            KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                if let Some(snap) = undo.pop() {
                                    redo.push(Snapshot {
                                        pixels: drawn_pixels.clone(),
                                        widgets: widgets.clone(),
                                    });
                                    drawn_pixels = snap.pixels;
                                    widgets = snap.widgets;
                                }
                            }
                            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                if let Some(snap) = redo.pop() {
                                    undo.push(Snapshot {
                                        pixels: drawn_pixels.clone(),
                                        widgets: widgets.clone(),
                                    });
                                    drawn_pixels = snap.pixels;
                                    widgets = snap.widgets;
                                }
                            }
                            KeyCode::Char('q') => break,
                            KeyCode::Char('f') => {
                                current_mode = FreestyleModes::Freehand;
                                ghost_pixels.clear();
                            }
                            KeyCode::Char('r') => {
                                current_mode = FreestyleModes::Rectangle;
                                ghost_pixels.clear();
                            }
                            KeyCode::Char('e') => {
                                current_mode = FreestyleModes::Eraser;
                                ghost_pixels.clear();
                            }
                            KeyCode::Char('s') => {
                                current_mode = FreestyleModes::Square;
                                ghost_pixels.clear();
                            }
                            KeyCode::Char('c') => {
                                sidebar_open = !sidebar_open;
                                ghost_pixels.clear();
                            }
                            KeyCode::Char('1') => current_color = (0, 0, 0),
                            KeyCode::Char('2') => current_color = (255, 255, 255),
                            KeyCode::Char('3') => current_color = (255, 0, 0),
                            KeyCode::Char('4') => current_color = (0, 255, 0),
                            KeyCode::Char('5') => current_color = (0, 0, 255),
                            KeyCode::Delete => {
                                undo.push(Snapshot {
                                    pixels: drawn_pixels.clone(),
                                    widgets: widgets.clone(),
                                });
                                redo.clear();
                                drawn_pixels.clear();
                                ghost_pixels.clear();
                                shape_start = None;
                                widgets.clear();
                                widget_start = None;
                            }
                            _ => {}
                        }
                    }
                }
                Event::Mouse(mouse_event) => match mouse_event.kind {
                    MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                        let mx = mouse_event.column;
                        let my = mouse_event.row;
                        let screen = terminal.size()?;
                        let sidebar = Rect::new(
                            screen.width - sidebar_width,
                            0,
                            sidebar_width,
                            screen.height,
                        );
                        if menu != MenuState::Closed {
                            menu_pick(
                                mx,
                                my,
                                menu_inner,
                                &mut app_mode,
                                &mut menu,
                                &mut menu_scroll,
                                &mut selected_widget,
                            );
                            continue;
                        }
                        let layout = sidebar_layout(sidebar);
                        typing = false;
                        if sidebar_open && mx == sidebar.x {
                            sidebar_drag = true;
                        } else if sidebar_open
                            && my == layout.red_slider.y
                            && mx >= layout.red_slider.x
                            && mx < layout.red_slider.right()
                        {
                            sidebar_sliders_drag = Some(0);
                            current_color.0 = slider_value(layout.red_slider, mx);
                        } else if sidebar_open
                            && my == layout.green_slider.y
                            && mx >= layout.green_slider.x
                            && mx < layout.green_slider.right()
                        {
                            sidebar_sliders_drag = Some(1);
                            current_color.1 = slider_value(layout.green_slider, mx);
                        } else if sidebar_open
                            && my == layout.blue_slider.y
                            && mx >= layout.blue_slider.x
                            && mx < layout.blue_slider.right()
                        {
                            sidebar_sliders_drag = Some(2);
                            current_color.2 = slider_value(layout.blue_slider, mx);
                        } else if sidebar_open
                            && my == layout.swatches.y
                            && mx >= layout.swatches.x
                            && mx < layout.swatches.right()
                        {
                            let distance = (mx - layout.swatches.x) as usize;
                            if distance % 4 != 3 {
                                let index = distance / 4;
                                let slots = ((layout.swatches.width + 1) / 4) as usize;
                                if index < slots && index < SWATCH_COLORS.len() {
                                    current_color = SWATCH_COLORS[index];
                                }
                            }
                        } else if sidebar_open
                            && my >= layout.history.y
                            && my < layout.history.bottom()
                            && mx >= layout.history.x
                            && mx < layout.history.right()
                        {
                            let col_distance = (mx - layout.history.x) as usize;
                            let row_distance = (my - layout.history.y) as usize;
                            let slots = ((layout.history.width + 1) / 4) as usize;
                            if col_distance % 4 != 3 {
                                let index = row_distance * slots + col_distance / 4;
                                if index < history.len() {
                                    current_color = history[index];
                                }
                            }
                        } else if sidebar_open
                            && my >= layout.code_input.y
                            && my < layout.code_input.bottom()
                            && mx >= layout.code_input.x
                            && mx < layout.code_input.right()
                        {
                            typing = true;
                            color_input.clear();
                        }
                        let on_panel = sidebar_open
                            && mx >= sidebar.x
                            && mx < sidebar.right()
                            && my >= sidebar.y
                            && my < sidebar.bottom();
                        if sidebar_drag {
                            sidebar_width = (screen.width - mx).max(25).min(screen.width / 2)
                        } else if !on_panel {
                            if app_mode == AppMode::Widgets {
                                if selected_widget.is_none() {
                                    menu = MenuState::Palette;
                                    menu_scroll = 0;
                                } else {
                                    widget_start = Some((mx, my));
                                    widget_end = (mx, my);
                                }
                                continue;
                            }
                            undo.push(Snapshot {
                                pixels: drawn_pixels.clone(),
                                widgets: widgets.clone(),
                            });
                            if undo.len() > 50 {
                                undo.remove(0);
                            }
                            redo.clear();
                            shape_start = Some((mx, my));
                            if current_mode == FreestyleModes::Freehand {
                                drawn_pixels.push(Pixels {
                                    x: mx,
                                    y: my,
                                    color: current_color,
                                });
                                history_remember(&mut history, current_color);
                            } else if current_mode == FreestyleModes::Eraser {
                                drawn_pixels.retain(|p| p.x != mx || p.y != my);
                            }
                        }
                    }

                    MouseEventKind::Drag(crossterm::event::MouseButton::Left) => {
                        let mx = mouse_event.column;
                        let my = mouse_event.row;

                        if widget_start.is_some() {
                            widget_end = (mx, my);
                            continue;
                        }

                        let screen = terminal.size()?;
                        let sidebar = Rect::new(
                            screen.width - sidebar_width,
                            0,
                            sidebar_width,
                            screen.height,
                        );

                        let on_panel = sidebar_open
                            && mx >= sidebar.x
                            && mx < sidebar.right()
                            && my >= sidebar.y
                            && my < sidebar.bottom();
                        let layout = sidebar_layout(sidebar);
                        if sidebar_drag {
                            sidebar_width = (screen.width - mx).max(25).min(screen.width / 2);
                        } else if let Some(channel) = sidebar_sliders_drag {
                            match channel {
                                0 => current_color.0 = slider_value(layout.red_slider, mx),
                                1 => current_color.1 = slider_value(layout.green_slider, mx),
                                _ => current_color.2 = slider_value(layout.blue_slider, mx),
                            }
                        } else if !on_panel {
                            if current_mode == FreestyleModes::Freehand {
                                drawn_pixels.push(Pixels {
                                    x: mx,
                                    y: my,
                                    color: current_color,
                                });
                            } else if current_mode == FreestyleModes::Eraser {
                                drawn_pixels.retain(|p| p.x != mx || p.y != my);
                            } else if current_mode == FreestyleModes::Rectangle {
                                if let Some((start_x, start_y)) = shape_start {
                                    ghost_pixels = rectangle_pixels((start_x, start_y), (mx, my));
                                }
                            } else if current_mode == FreestyleModes::Square {
                                if let Some((start_x, start_y)) = shape_start {
                                    let (end_x, end_y) = square_math((start_x, start_y), (mx, my));
                                    ghost_pixels =
                                        rectangle_pixels((start_x, start_y), (end_x, end_y));
                                }
                            }
                        }
                    }
                    MouseEventKind::ScrollUp => {
                        if menu != MenuState::Closed {
                            menu_scroll = menu_scroll.saturating_sub(MENU_ROW_H);
                        }
                    }
                    MouseEventKind::ScrollDown => {
                        if menu != MenuState::Closed {
                            let max = menu_max_scroll(&menu, menu_inner);
                            menu_scroll = (menu_scroll + MENU_ROW_H).min(max);
                        }
                    }

                    MouseEventKind::Moved => {
                        mouse_pos_glow = (mouse_event.column, mouse_event.row);
                    }

                    MouseEventKind::Up(crossterm::event::MouseButton::Left) => {
                        if let Some(start) = widget_start {
                            let rect = widget_rect_from_drag(start, widget_end);
                            if let Some(index) = selected_widget {
                                undo.push(Snapshot {
                                    pixels: drawn_pixels.clone(),
                                    widgets: widgets.clone(),
                                });
                                redo.clear();
                                widgets.push(PlacedWidget {
                                    kind: PALETTE[index].kind.clone(),
                                    x: rect.x,
                                    y: rect.y,
                                    w: rect.width,
                                    h: rect.height,
                                    color: current_color,
                                });
                            }
                            widget_start = None;
                            continue;
                        }
                        if current_mode == FreestyleModes::Rectangle {
                            if let Some((start_x, start_y)) = shape_start {
                                let mx = mouse_event.column;
                                let my = mouse_event.row;
                                for (x, y) in rectangle_pixels((start_x, start_y), (mx, my)) {
                                    drawn_pixels.push(Pixels {
                                        x,
                                        y,
                                        color: current_color,
                                    });
                                    history_remember(&mut history, current_color);
                                }
                            }
                        } else if current_mode == FreestyleModes::Square {
                            if let Some((start_x, start_y)) = shape_start {
                                let mx = mouse_event.column;
                                let my = mouse_event.row;
                                let (end_x, end_y) = square_math((start_x, start_y), (mx, my));
                                for (x, y) in rectangle_pixels((start_x, start_y), (end_x, end_y)) {
                                    drawn_pixels.push(Pixels {
                                        x,
                                        y,
                                        color: current_color,
                                    });
                                    history_remember(&mut history, current_color);
                                }
                            }
                        }
                        shape_start = None;
                        sidebar_sliders_drag = None;
                        sidebar_drag = false;
                        ghost_pixels.clear();
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
    history_save(&history);
    Ok(())
}
