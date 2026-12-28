mod pictures;
use anyhow::{Result, ensure};
use gpui::StyledImage;
use gpui::{AppContext, Entity, EventEmitter, FocusHandle, Focusable, Task, rgb};
use project::{Project, ProjectEntryId, ProjectPath};
use std::{fs::File, io::BufReader, path::Path};
use ui::prelude::*;
use umya_spreadsheet::{
    self as excel, HorizontalAlignmentValues as H, VerticalAlignmentValues as V,
};
use workspace::{
    Item,
    item::{ItemBufferKind, ProjectItem},
    pane::Pane,
};

pub(super) struct Workbook {
    path: ProjectPath,
    entry: Option<ProjectEntryId>,
    title: String,
    data: Result<Data>,
}

struct Data {
    book: excel::Spreadsheet,
    sheets: Vec<Sheet>,
}

struct Sheet {
    pictures: Vec<pictures::Picture>,
    index: usize,
    x: Vec<f32>,
    y: Vec<f32>,
    merges: Vec<Rect>,
    occupied: Vec<(usize, usize)>,
}

#[derive(Clone, Copy)]
struct Rect {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

fn offsets(count: usize, mut size: impl FnMut(u32) -> f32) -> Vec<f32> {
    let mut result = vec![0.];
    let mut total = 0.;
    for i in 1..=count {
        total += size(i as u32);
        result.push(total);
    }
    result
}

fn load(path: &Path) -> Result<Data> {
    let file = File::open(path)?;
    ensure!(file.metadata()?.len() <= 64 * 1024 * 1024, "XLSX > 64 MiB");
    let mut archive = zip::ZipArchive::new(BufReader::new(file))?;
    let mut remaining = 192_u64 * 1024 * 1024;
    for i in 0..archive.len() {
        remaining = remaining
            .checked_sub(archive.by_index_raw(i)?.size())
            .ok_or_else(|| anyhow::anyhow!("XLSX > 192 MiB (uncompressed)"))?;
    }
    let mut all_pictures = pictures::read(&mut archive);
    let book = excel::reader::xlsx::read_reader(archive.into_inner(), true)?;
    let mut sheets = Vec::new();
    for (index, sheet) in book.get_sheet_collection().iter().enumerate() {
        if matches!(sheet.get_sheet_state(), "hidden" | "veryHidden") {
            continue;
        }
        let (cols, rows) = sheet.get_highest_column_and_row();
        let (mut width, mut height) = (cols.max(1) as usize, rows.max(1) as usize);
        let mut merges = Vec::new();
        for m in sheet.get_merge_cells() {
            if let (Some(l), Some(t), Some(r), Some(b)) = (
                m.get_coordinate_start_col(),
                m.get_coordinate_start_row(),
                m.get_coordinate_end_col(),
                m.get_coordinate_end_row(),
            ) {
                let (l, t, r, b) = (
                    *l.get_num() as usize,
                    *t.get_num() as usize,
                    *r.get_num() as usize,
                    *b.get_num() as usize,
                );
                if l > 0 && t > 0 && r >= l && b >= t {
                    width = width.max(r);
                    height = height.max(b);
                    merges.push(Rect {
                        left: l - 1,
                        top: t - 1,
                        right: r,
                        bottom: b,
                    });
                }
            }
        }
        ensure!(
            width <= 16384 && height <= 1048576,
            "Invalid XLSX dimensions"
        );
        let pictures = all_pictures.remove(sheet.get_name()).unwrap_or_default();
        for picture in &pictures {
            picture.expand(&mut width, &mut height);
        }
        width = width.max(26);
        height = height.max(100);
        let defaults = sheet.get_sheet_format_properties();
        let default_width = *defaults.get_default_column_width() as f32;
        let default_height = *defaults.get_default_row_height() as f32;
        let mut widths = vec![
            if default_width > 0. {
                (default_width * 7.).round().clamp(3., 1800.)
            } else {
                64.
            };
            width
        ];
        for col in sheet.get_column_dimensions() {
            if let Some(w) = widths.get_mut((*col.get_col_num() as usize).saturating_sub(1)) {
                if *col.get_hidden() {
                    *w = 0.
                } else if *col.get_width() > 0. {
                    *w = (*col.get_width() as f32 * 7.).round().clamp(3., 1800.);
                }
            }
        }
        let x = offsets(width, |i| widths[i as usize - 1]);
        let y = offsets(height, |i| match sheet.get_row_dimension(&i) {
            Some(row) if *row.get_hidden() => 0.,
            Some(row) if *row.get_height() > 0. => {
                (*row.get_height() as f32 * 4. / 3.).clamp(3., 600.)
            }
            _ if default_height > 0. => (default_height * 4. / 3.).clamp(3., 600.),
            _ => 20.,
        });
        // Keep styled blanks transparent to text overflow, but never cross a formula.
        let mut occupied = Vec::new();
        for cell in sheet.get_cell_collection() {
            if cell.get_value().is_empty() && cell.get_formula().is_empty() {
                continue;
            }
            let pos = cell.get_coordinate();
            let (row, col) = (*pos.get_row_num() as usize, *pos.get_col_num() as usize);
            if (1..=height).contains(&row) && (1..=width).contains(&col) {
                occupied.push((row - 1, col - 1));
            }
        }
        occupied.sort_unstable();
        sheets.push(Sheet {
            pictures,
            occupied,
            index,
            x,
            y,
            merges,
        });
    }
    ensure!(!sheets.is_empty(), "No visible worksheets");
    Ok(Data { book, sheets })
}

impl project::ProjectItem for Workbook {
    fn try_open(
        project: &Entity<Project>,
        path: &ProjectPath,
        cx: &mut App,
    ) -> Option<Task<Result<Entity<Self>>>> {
        let project = project.read(cx);
        if !project.is_local() {
            return None;
        }
        let abs = project.absolute_path(path, cx)?;
        if !abs.extension()?.eq_ignore_ascii_case("xlsx") {
            return None;
        }
        let entry = project.entry_for_path(path, cx).map(|e| e.id);
        let title = abs.file_name()?.to_string_lossy().into_owned();
        let path = path.clone();
        let task = cx.background_executor().spawn(async move {
            std::panic::catch_unwind(|| load(&abs))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Invalid XLSX")))
        });
        Some(cx.spawn(async move |cx| {
            let data = task.await;
            Ok(cx.new(|_| Self {
                path,
                entry,
                title,
                data,
            }))
        }))
    }
    fn project_path(&self, _: &App) -> Option<ProjectPath> {
        Some(self.path.clone())
    }
    fn entry_id(&self, _: &App) -> Option<ProjectEntryId> {
        self.entry
    }
    fn is_dirty(&self) -> bool {
        false
    }
}

struct Pan {
    origin: gpui::Point<gpui::Pixels>,
    offset: (f32, f32),
    moved: bool,
}

pub(super) struct Preview {
    pan: Option<Pan>,
    workbook: Entity<Workbook>,
    focus: FocusHandle,
    active: usize,
    offset: (f32, f32),
    selected: Option<(usize, usize)>,
    viewport: gpui::ScrollHandle,
}

impl Focusable for Preview {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl EventEmitter<()> for Preview {}
impl Item for Preview {
    type Event = ();
    fn tab_content_text(&self, _: usize, cx: &App) -> SharedString {
        self.workbook.read(cx).title.clone().into()
    }
    fn buffer_kind(&self, _: &App) -> ItemBufferKind {
        ItemBufferKind::Singleton
    }
    fn for_each_project_item(
        &self,
        cx: &App,
        f: &mut dyn FnMut(gpui::EntityId, &dyn project::ProjectItem),
    ) {
        f(self.workbook.entity_id(), self.workbook.read(cx))
    }
}
impl ProjectItem for Preview {
    type Item = Workbook;
    fn for_project_item(
        _: Entity<Project>,
        _: Option<&Pane>,
        workbook: Entity<Workbook>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            workbook,
            focus: cx.focus_handle(),
            active: 0,
            pan: None,
            offset: (0., 0.),
            selected: None,
            viewport: gpui::ScrollHandle::new(),
        }
    }
}

fn label(mut col: usize) -> String {
    let mut result = String::new();
    loop {
        result.insert(0, (b'A' + (col % 26) as u8) as char);
        if col < 26 {
            return result;
        }
        col = col / 26 - 1;
    }
}

fn area(x: f32, y: f32, w: f32, h: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .overflow_hidden()
}
fn color(c: &excel::Color, theme: &excel::drawing::Theme, default: u32) -> u32 {
    let s = c.get_argb_with_theme(theme);
    s.get(s.len().saturating_sub(6)..)
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        .unwrap_or(default)
}

fn decimal(number: f64, code: &str) -> Option<String> {
    let (pattern, percent) = code.strip_suffix('%').map_or((code, false), |p| (p, true));
    let (integer, fraction) = pattern.split_once('.').unwrap_or((pattern, ""));
    if !matches!(integer, "0" | "#,##0")
        || fraction.len() > 15
        || !fraction.bytes().all(|v| v == b'0')
    {
        return None;
    }
    let number = if percent { number * 100. } else { number };
    let mut out = format!("{:.*}", fraction.len(), number.abs());
    if integer == "#,##0" {
        let mut pos = out.find('.').unwrap_or(out.len());
        while pos > 3 {
            pos -= 3;
            out.insert(pos, ',');
        }
    }
    if number < 0. {
        out.insert(0, '-');
    }
    if percent {
        out.push('%');
    }
    Some(out)
}

fn value(cell: &excel::Cell) -> String {
    if cell.get_value().is_empty() && !cell.get_formula().is_empty() {
        return format!("={}", cell.get_formula());
    }
    if cell.get_data_type() == "n" {
        if let Some(n) = cell.get_value_number()
            && let Some(format) = cell.get_style().get_number_format()
            && let Some(v) = decimal(n, format.get_format_code())
        {
            return v;
        }
        std::panic::catch_unwind(|| cell.get_formatted_value())
            .unwrap_or_else(|_| cell.get_value().to_string())
    } else {
        cell.get_value().to_string()
    }
}

fn paint_text(mut view: gpui::Div, cell: &excel::Cell, theme: &excel::drawing::Theme) -> gpui::Div {
    let style = cell.get_style();
    let mut text = div()
        .w_full()
        .px(px(4.))
        .text_color(rgb(0x111111))
        .text_size(px(14.))
        .line_height(px(17.));
    if let Some(font) = style.get_font() {
        let size = (*font.get_size() as f32 * 4. / 3.).clamp(6., 180.);
        if !font.get_name().is_empty() {
            text = text.font_family(font.get_name().to_owned());
        }
        text = text
            .text_size(px(size))
            .line_height(px(size * 1.2))
            .text_color(rgb(color(font.get_color(), theme, 0x111111)))
            .when(*font.get_bold(), |v| v.font_weight(gpui::FontWeight::BOLD))
            .when(*font.get_italic(), |v| v.italic())
            .when(*font.get_strikethrough(), |v| v.line_through())
            .when(
                !matches!(
                    font.get_font_underline().get_val(),
                    excel::UnderlineValues::None
                ),
                |v| v.underline(),
            );
    }
    let alignment = style.get_alignment();
    let horizontal = alignment.map(|a| a.get_horizontal()).unwrap_or(&H::General);
    text = match horizontal {
        H::Center | H::CenterContinuous => text.text_center(),
        H::Right => text.text_right(),
        H::General if cell.get_data_type() == "n" => text.text_right(),
        _ => text,
    };
    if !alignment.is_some_and(|a| *a.get_wrap_text()) {
        text = text.whitespace_nowrap();
    }
    view = match alignment.map(|a| a.get_vertical()) {
        Some(V::Center) => view.justify_center(),
        Some(V::Top) => view.justify_start(),
        _ => view.justify_end(),
    };
    view.child(text.flex_none().child(value(cell)))
}

fn overflow_end(
    row: usize,
    col: usize,
    viewport_end: usize,
    next: Option<(usize, usize)>,
    merges: &[(usize, usize)],
) -> usize {
    let mut end = viewport_end;
    if let Some((next_row, next_col)) = next
        && next_row == row
    {
        end = end.min(next_col);
    }
    for &(left, _) in merges {
        if left > col {
            end = end.min(left);
        }
    }
    end
}

fn overflows_right(cell: &excel::Cell) -> bool {
    let alignment = cell.get_style().get_alignment();
    cell.get_data_type() == "s"
        && alignment.is_none_or(|a| {
            !a.get_wrap_text()
                && matches!(a.get_horizontal(), H::Left | H::General)
                && *a.get_text_rotation() == 0
        })
}

fn paint(
    mut view: gpui::Div,
    cell: &excel::Cell,
    theme: &excel::drawing::Theme,
    w: f32,
    h: f32,
) -> gpui::Div {
    let style = cell.get_style();
    if let Some(bg) = style.get_background_color() {
        view = view.bg(rgb(color(bg, theme, 0xffffff)));
    }
    if let Some(borders) = style.get_borders() {
        for (side, border) in [
            borders.get_left(),
            borders.get_top(),
            borders.get_right(),
            borders.get_bottom(),
        ]
        .into_iter()
        .enumerate()
        {
            let weight = match border.get_border_style() {
                "" | "none" => continue,
                "thick" | "double" => 3.,
                s if s.starts_with("medium") => 2.,
                _ => 1.,
            };
            let edge = match side {
                0 => area(0., 0., weight, h),
                1 => area(0., 0., w, weight),
                2 => area(w - weight, 0., weight, h),
                _ => area(0., h - weight, w, weight),
            };
            view = view.child(edge.bg(rgb(color(border.get_color(), theme, 0))));
        }
    }
    view
}

fn visible(axis: &[f32], start: f32, length: f32) -> std::ops::Range<usize> {
    axis.partition_point(|&v| v <= start).saturating_sub(1)
        ..axis
            .partition_point(|&v| v < start + length)
            .min(axis.len() - 1)
}

const LEFT: f32 = 54.;
const TOP: f32 = 26.;
impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chinese = ui::locale::is_chinese(cx);
        let model = self.workbook.read(cx);
        let data = match &model.data {
            Ok(data) => data,
            Err(e) => {
                return div().p_4().child(format!(
                    "{} · {e}",
                    if chinese {
                        "无法预览工作簿"
                    } else {
                        "Cannot preview workbook"
                    }
                ));
            }
        };
        let sheet = &data.sheets[self.active];
        let source = &data.book.get_sheet_collection()[sheet.index];
        let (left, top) = (LEFT, TOP);
        let (xs, ys) = (&sheet.x, &sheet.y);
        let bounds = self.viewport.bounds().size;
        let screen = window.viewport_size();
        let width = if bounds.width > px(0.) {
            bounds.width
        } else {
            screen.width
        };
        let height = if bounds.height > px(0.) {
            bounds.height
        } else {
            screen.height
        };
        let mut right_edge = xs.last().copied().unwrap_or_default();
        let mut bottom_edge = ys.last().copied().unwrap_or_default();
        for pic in &sheet.pictures {
            if let Some((_, _, r, b)) = pic.bounds(xs, ys) {
                right_edge = right_edge.max(r);
                bottom_edge = bottom_edge.max(b);
            }
        }
        let max_x = (right_edge + left - f32::from(width)).max(0.);
        let max_y = (bottom_edge + top - f32::from(height)).max(0.);
        let (ox, oy) = (self.offset.0.min(max_x), self.offset.1.min(max_y));
        let cols = visible(xs, ox, f32::from(width));
        let rows = visible(ys, oy, f32::from(height));
        let mut grid = div()
            .id("xlsx-grid")
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(rgb(0xffffff))
            .track_scroll(&self.viewport)
            .cursor(if self.pan.is_some() {
                gpui::CursorStyle::ClosedHand
            } else {
                gpui::CursorStyle::OpenHand
            })
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.pan = Some(Pan {
                        origin: e.position,
                        offset: (ox, oy),
                        moved: false,
                    });
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                let Some(pan) = this.pan.as_mut() else { return };
                if e.pressed_button != Some(gpui::MouseButton::Left) {
                    this.pan = None;
                    cx.notify();
                    return;
                }
                let delta = e.position - pan.origin;
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                if !pan.moved && dx * dx + dy * dy < 16. {
                    return;
                }
                pan.moved = true;
                this.offset = (
                    (pan.offset.0 - dx).clamp(0., max_x),
                    (pan.offset.1 - dy).clamp(0., max_y),
                );
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pan = None;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.pan.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_scroll_wheel(cx.listener(move |this, e: &gpui::ScrollWheelEvent, _, cx| {
                let d = e.delta.pixel_delta(px(28.));
                let (mut dx, mut dy) = (f32::from(d.x), f32::from(d.y));
                if e.modifiers.shift && dx == 0. {
                    dx = dy;
                    dy = 0.;
                }
                this.offset = ((ox - dx).clamp(0., max_x), (oy - dy).clamp(0., max_y));
                cx.notify();
            }));
        let mut cells = Vec::new();
        let mut covered = std::collections::HashSet::new();
        let mut barriers = vec![Vec::new(); rows.len()];
        for &m in &sheet.merges {
            for r in m.top.max(rows.start)..m.bottom.min(rows.end) {
                barriers[r - rows.start].push((m.left, m.right));
            }
            if m.right <= cols.start
                || m.left >= cols.end
                || m.bottom <= rows.start
                || m.top >= rows.end
            {
                continue;
            }
            for r in m.top.max(rows.start)..m.bottom.min(rows.end) {
                for c in m.left.max(cols.start)..m.right.min(cols.end) {
                    covered.insert((c, r));
                }
            }
            cells.push(m);
        }
        for r in rows.clone() {
            if ys[r + 1] <= ys[r] {
                continue;
            }
            for c in cols.clone() {
                if xs[c + 1] > xs[c] && !covered.contains(&(c, r)) {
                    cells.push(Rect {
                        left: c,
                        top: r,
                        right: c + 1,
                        bottom: r + 1,
                    });
                }
            }
        }
        let mut labels = Vec::new();
        for rect in cells {
            let (c, r) = (rect.left, rect.top);
            let (w, h) = (xs[rect.right] - xs[c], ys[rect.bottom] - ys[r]);
            if w <= 0. || h <= 0. {
                continue;
            }
            let item = source.get_cell(((c + 1) as u32, (r + 1) as u32));
            let filled = item.is_some_and(|cell| cell.get_style().get_background_color().is_some());
            let mut cell = area(left + xs[c] - ox, top + ys[r] - oy, w, h)
                .flex()
                .flex_col();
            cell = cell.bg(rgb(0xffffff)).when(!filled, |v| {
                v.child(area(w - 1., 0., 1., h).bg(rgb(0xe1e5e8)))
                    .child(area(0., h - 1., w, 1.).bg(rgb(0xe1e5e8)))
            });
            if let Some(item) = item {
                cell = paint(cell, item, data.book.get_theme(), w, h);
                if rect.right > c + 1 || rect.bottom > r + 1 {
                    labels.push((rect, item));
                }
            }
            if self.selected == Some((c, r)) {
                cell = cell.child(area(0., 0., w, h).border_2().border_color(rgb(0x168557)));
            }
            grid = grid.child(cell.on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if !this.pan.as_ref().is_some_and(|pan| !pan.moved) {
                        return;
                    }
                    this.focus.focus(window, cx);
                    this.selected = Some((c, r));
                    cx.notify();
                }),
            ));
        }
        // Include the previous occupied column when its text begins outside the viewport.
        for r in rows.clone() {
            if ys[r + 1] <= ys[r] {
                continue;
            }
            let first = sheet
                .occupied
                .partition_point(|&pos| pos < (r, cols.start))
                .saturating_sub(1);
            let blocks = &barriers[r - rows.start];
            for (i, &(row, c)) in sheet.occupied.iter().enumerate().skip(first) {
                if row < r {
                    continue;
                }
                if row > r || c >= cols.end {
                    break;
                }
                if xs[c + 1] <= xs[c] || blocks.iter().any(|&(l, end)| l <= c && c < end) {
                    continue;
                }
                let Some(item) = source.get_cell(((c + 1) as u32, (r + 1) as u32)) else {
                    continue;
                };
                let right = if overflows_right(item) {
                    overflow_end(r, c, cols.end, sheet.occupied.get(i + 1).copied(), blocks)
                } else {
                    c + 1
                };
                if right > cols.start {
                    labels.push((
                        Rect {
                            left: c,
                            top: r,
                            right,
                            bottom: r + 1,
                        },
                        item,
                    ));
                }
            }
        }
        // Paint after all cell backgrounds so a blank neighbor cannot cover the label.
        for (rect, item) in labels {
            let (x, y) = (xs[rect.left], ys[rect.top]);
            let layer = area(
                left + x - ox,
                top + y - oy,
                xs[rect.right] - x,
                ys[rect.bottom] - y,
            )
            .flex()
            .flex_col();
            grid = grid.child(paint_text(layer, item, data.book.get_theme()));
        }
        for picture in &sheet.pictures {
            let Some((l, t, r, b)) = picture.bounds(xs, ys) else {
                continue;
            };
            if r <= ox || b <= oy || l >= ox + f32::from(width) || t >= oy + f32::from(height) {
                continue;
            }
            grid = grid.child(
                area(left + l - ox, top + t - oy, r - l, b - t).child(
                    gpui::img(picture.image.clone())
                        .size_full()
                        .object_fit(gpui::ObjectFit::Fill),
                ),
            );
        }
        let header = |x, y, w, h| {
            area(x, y, w, h)
                .bg(rgb(0xf2f5f7))
                .text_color(rgb(0x51606b))
                .text_size(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .border_b_1()
                .border_r_1()
                .border_color(rgb(0xd6dce0))
        };
        for c in cols {
            if xs[c + 1] > xs[c] {
                grid = grid
                    .child(header(left + xs[c] - ox, 0., xs[c + 1] - xs[c], top).child(label(c)));
            }
        }
        for r in rows {
            if ys[r + 1] > ys[r] {
                grid = grid.child(
                    header(0., top + ys[r] - oy, left, ys[r + 1] - ys[r])
                        .child((r + 1).to_string()),
                );
            }
        }
        grid = grid.child(header(0., 0., left, top));
        let mut tabs = h_flex()
            .id("xlsx-tabs")
            .overflow_x_scroll()
            .flex_none()
            .h(px(34.))
            .bg(rgb(0xf2f5f7));
        for (i, s) in data.sheets.iter().enumerate() {
            let name = data.book.get_sheet_collection()[s.index]
                .get_name()
                .to_owned();
            tabs = tabs.child(
                h_flex()
                    .id(("sheet", i))
                    .flex_none()
                    .h_full()
                    .px_3()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(rgb(0x48515c))
                    .when(i == self.active, |v| {
                        v.bg(rgb(0xffffff))
                            .border_b_2()
                            .border_color(rgb(0x168557))
                            .text_color(rgb(0x11764a))
                            .font_weight(gpui::FontWeight::BOLD)
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pan = None;
                        this.active = i;
                        this.offset = (0., 0.);
                        this.selected = None;
                        cx.notify();
                    })),
            );
        }
        let status = if chinese { "只读" } else { "Read only" };
        let info = if let Some((c, r)) = self.selected {
            let detail = source
                .get_cell(((c + 1) as u32, (r + 1) as u32))
                .map(|item| {
                    if item.get_formula().is_empty() {
                        value(item)
                    } else {
                        format!("={}", item.get_formula())
                    }
                })
                .unwrap_or_default();
            format!("{}{}    │    {}", label(c), r + 1, detail)
        } else if chinese {
            "按住左键拖动画布，Shift + 滚轮横向滚动".to_owned()
        } else {
            "Drag to pan, Shift + wheel to scroll horizontally".to_owned()
        };
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "c"
                    && (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                    && let Some((c, r)) = this.selected
                    && let Ok(data) = &this.workbook.read(cx).data
                    && let Some(cell) = data.book.get_sheet_collection()
                        [data.sheets[this.active].index]
                        .get_cell(((c + 1) as u32, (r + 1) as u32))
                {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(value(cell)));
                    cx.stop_propagation();
                }
            }))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(32.))
                    .px_3()
                    .gap_3()
                    .bg(rgb(0xffffff))
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(0x11764a))
                            .child(format!("XLSX  ·  {status}")),
                    )
                    .child(div().truncate().text_color(rgb(0x48515c)).child(info)),
            )
            .child(grid)
            .child(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_spills_only_through_empty_neighbors() {
        assert_eq!(overflow_end(8, 2, 20, None, &[]), 20);
        assert_eq!(overflow_end(8, 2, 20, Some((9, 1)), &[]), 20);
        assert_eq!(overflow_end(8, 2, 20, Some((8, 3)), &[]), 3);
        assert_eq!(
            overflow_end(8, 2, 20, Some((8, 12)), &[(9, 11), (0, 2), (6, 8)]),
            6
        );
        assert_eq!(overflow_end(8, 2, 7, Some((8, 12)), &[]), 7);
    }

    #[test]
    fn wrapped_and_numeric_cells_stay_in_bounds() {
        let mut cell = excel::Cell::default();
        cell.set_value("长文本");
        assert!(overflows_right(&cell));
        cell.get_style_mut().get_alignment_mut().set_wrap_text(true);
        assert!(!overflows_right(&cell));
        let mut number = excel::Cell::default();
        number.set_value_number(12345.);
        assert!(!overflows_right(&number));
    }
}
