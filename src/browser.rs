//! What was found: the list, the map and what can be done with a file.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{
    self, Align, Button, CentralPanel, Context, CursorIcon, Frame, Id, Key, Layout, Margin, Modal,
    Panel, PointerButton, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::locale::Text;
use crate::look::{self, ACCENT, BACKGROUND, CARD, PALE, RAISED, TEXT, TRACK, WARNING};
use crate::scan::Outcome;
use crate::system::{self, Space};
use crate::tree::{Entry, Kind, Kinds, State};
use crate::treemap::{Cell, HEADER, Map};

const ROW: f32 = 44.0;
/// How many files the list of the largest ones has.
const LARGE_FILES: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Contents,
    LargeFiles,
}

/// What the rest of the program has to do.
pub enum Wish {
    GoBack,
    ScanAgain,
}

/// Where a file or a folder is: the numbers in the lists of folders, from the top.
type Place = Vec<usize>;

struct Selected {
    place: Place,
    path: String,
    /// Cannot be removed.
    protected: bool,
    /// A program may stop working without it.
    program: bool,
}

struct Notice {
    text: &'static str,
    good: bool,
}

/// Work with files that goes on in another thread.
enum Work {
    Recycle { place: Place, done: Receiver<bool> },
    Show { done: Receiver<bool> },
}

pub struct Browser {
    text: &'static Text,
    /// What was scanned.
    pub path: PathBuf,
    tree: Entry,
    disk: Option<Space>,
    locked: u64,
    /// The folder that is shown now.
    view: Place,
    selected: Option<Selected>,
    pub tab: Tab,
    filter: Option<Kind>,
    /// Everything below is made again when the folder or the filter changes.
    fresh: bool,
    kinds: Kinds,
    large_files: Vec<Place>,
    map: Map,
    map_area: Rect,
    /// How far the list is scrolled.
    scroll: f32,
    scroll_to_selected: bool,
    asking: bool,
    work: Option<Work>,
    /// The disk is invented, so nothing real may be touched.
    pub invented: bool,
    notice: Option<Notice>,
}

impl Browser {
    pub fn new(text: &'static Text, path: PathBuf, outcome: Outcome) -> Self {
        Self {
            text,
            path,
            tree: outcome.tree,
            disk: outcome.disk,
            locked: outcome.locked,
            view: Vec::new(),
            selected: None,
            tab: Tab::Contents,
            filter: None,
            fresh: false,
            kinds: Kinds::default(),
            large_files: Vec::new(),
            map: Map::default(),
            map_area: Rect::NOTHING,
            scroll: 0.0,
            scroll_to_selected: false,
            asking: false,
            work: None,
            invented: false,
            notice: None,
        }
    }

    fn folder(&self) -> &Entry {
        self.tree.at(&self.view).unwrap_or(&self.tree)
    }

    fn name<'a>(&'a self, entry: &'a Entry) -> &'a str {
        match entry.state {
            State::Rest => self.text.rest,
            _ => &entry.name,
        }
    }

    fn open(&mut self, place: Place) {
        let can_open = self
            .tree
            .at(&place)
            .is_some_and(|entry| entry.folder && entry.state == State::Normal);
        if can_open {
            self.view = place;
            self.selected = None;
            self.fresh = false;
        }
    }

    fn go_up(&mut self) {
        let Some(index) = self.view.pop() else { return };
        let mut place = self.view.clone();
        place.push(index);
        self.fresh = false;
        self.select(place);
    }

    pub fn select(&mut self, place: Place) {
        let Some(entry) = self.tree.at(&place) else {
            return;
        };
        if self
            .selected
            .as_ref()
            .is_some_and(|selected| selected.place == place)
        {
            return;
        }
        let path = self.tree.full_path(&place);
        self.selected = Some(Selected {
            protected: place.is_empty()
                || entry.state == State::Rest
                || system::is_protected(&path),
            program: system::belongs_to_programs(&path),
            place,
            path,
        });
        self.scroll_to_selected = true;
        self.notice = None;
    }

    /// Finds an entry by the names of the folders on the way to it.
    fn place_of(&self, names: &[&str]) -> Option<Place> {
        let mut entry = &self.tree;
        let mut place = Vec::new();
        for name in names {
            let index = entry
                .children
                .iter()
                .position(|child| &*child.name == *name)?;
            place.push(index);
            entry = &entry.children[index];
        }
        Some(place)
    }

    pub fn open_names(&mut self, names: &[&str]) {
        if let Some(place) = self.place_of(names) {
            self.open(place);
        }
    }

    pub fn select_names(&mut self, names: &[&str]) {
        if let Some(place) = self.place_of(names) {
            self.select(place);
        }
    }

    pub fn ask_to_recycle(&mut self) {
        let can = self
            .selected
            .as_ref()
            .is_some_and(|selected| !selected.protected);
        self.asking = can && self.work.is_none();
    }

    /// Runs outside of the main thread, because Windows may need a lot of time.
    fn start(
        &mut self,
        ctx: &Context,
        work: impl FnOnce(Receiver<bool>) -> Work,
        action: impl FnOnce() -> bool + Send + 'static,
    ) {
        let (sender, done) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(action());
            ctx.request_repaint();
        });
        self.work = Some(work(done));
        self.notice = None;
    }

    fn recycle(&mut self, ctx: &Context) {
        let Some(selected) = &self.selected else {
            return;
        };
        let (place, path) = (selected.place.clone(), selected.path.clone());
        let invented = self.invented;
        self.start(
            ctx,
            |done| Work::Recycle { place, done },
            move || invented || system::recycle(&path).is_ok(),
        );
    }

    fn show_in_explorer(&mut self, ctx: &Context) {
        if self.work.is_some() || self.invented {
            return;
        }
        let Some(selected) = &self.selected else {
            return;
        };
        let path = selected.path.clone();
        self.start(
            ctx,
            |done| Work::Show { done },
            move || system::show_in_explorer(&path).is_ok(),
        );
    }

    fn look_after_work(&mut self) {
        let done = match &self.work {
            Some(Work::Recycle { done, .. } | Work::Show { done }) => done.try_recv(),
            None => return,
        };
        let good = match done {
            Ok(good) => good,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => false,
        };
        match self.work.take() {
            Some(Work::Recycle { place, .. }) => {
                if good {
                    self.forget(&place);
                }
                self.notice = Some(Notice {
                    text: if good {
                        self.text.moved
                    } else {
                        self.text.not_moved
                    },
                    good,
                });
            }
            Some(Work::Show { .. }) if !good => {
                self.notice = Some(Notice {
                    text: self.text.not_shown,
                    good,
                });
            }
            _ => {}
        }
    }

    /// Takes something that is gone out of the tree.
    fn forget(&mut self, place: &[usize]) {
        // Sizes change the order, so the folder is found again by the names.
        let names: Vec<_> = (1..=self.view.len())
            .filter_map(|depth| self.tree.at(&self.view[..depth]))
            .map(|entry| entry.name.clone())
            .collect();
        self.tree.remove(place);
        self.view.clear();
        for name in names {
            let next = self
                .folder()
                .children
                .iter()
                .position(|entry| entry.name == name);
            match next {
                Some(index) => self.view.push(index),
                None => break,
            }
        }
        self.selected = None;
        self.fresh = false;
    }

    fn refresh(&mut self) {
        if self.fresh {
            return;
        }
        self.fresh = true;
        self.kinds = self.folder().kinds();
        self.large_files = self.folder().largest(self.filter, LARGE_FILES);
        for file in &mut self.large_files {
            file.splice(0..0, self.view.iter().copied());
        }
        self.map_area = Rect::NOTHING;
    }

    /// Places of everything in the list, in order.
    fn rows(&self) -> Vec<Place> {
        match self.tab {
            Tab::LargeFiles => self.large_files.clone(),
            Tab::Contents => (0..self.folder().children.len())
                .map(|index| {
                    let mut place = self.view.clone();
                    place.push(index);
                    place
                })
                .collect(),
        }
    }

    fn press_keys(&mut self, ctx: &Context) -> Option<Wish> {
        if self.asking || ctx.memory(|memory| memory.focused().is_some()) {
            return None;
        }
        let pressed = |key| ctx.input(|input| input.key_pressed(key));
        let back = ctx.input(|input| input.pointer.button_pressed(PointerButton::Extra1));
        if pressed(Key::F5) && self.work.is_none() {
            return Some(Wish::ScanAgain);
        }
        if pressed(Key::Backspace) || back {
            self.go_up();
        }
        if pressed(Key::Escape) {
            if self.selected.take().is_none() && self.filter.take().is_some() {
                self.fresh = false;
            }
            self.notice = None;
        }
        if pressed(Key::Delete) {
            self.ask_to_recycle();
        }
        if pressed(Key::Enter)
            && let Some(selected) = &self.selected
        {
            self.open(selected.place.clone());
        }
        let step = i64::from(pressed(Key::ArrowDown)) - i64::from(pressed(Key::ArrowUp));
        if step != 0 {
            let rows = self.rows();
            let current = self.selected.as_ref().and_then(|selected| {
                rows.iter()
                    .position(|place| selected.place.starts_with(place))
            });
            let next = match current {
                Some(row) => (row as i64 + step).clamp(0, rows.len() as i64 - 1),
                None => 0,
            };
            if let Some(place) = rows.into_iter().nth(next as usize) {
                self.select(place);
            }
        }
        None
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Wish> {
        self.look_after_work();
        let mut wish = self.press_keys(ui.ctx());
        self.refresh();
        let space = |margin| Frame::new().fill(BACKGROUND).inner_margin(margin);
        Panel::top("top")
            .frame(space(Margin::symmetric(14, 10)))
            .show_separator_line(false)
            .show(ui, |ui| {
                if let Some(asked) = self.top(ui) {
                    wish = Some(asked);
                }
            });
        Panel::left("list")
            .frame(space(Margin {
                left: 14,
                right: 8,
                top: 0,
                bottom: 14,
            }))
            .default_size(350.0)
            .size_range(280.0..=560.0)
            .show_separator_line(false)
            .show(ui, |ui| self.left(ui));
        CentralPanel::default()
            .frame(space(Margin {
                left: 0,
                right: 14,
                top: 0,
                bottom: 10,
            }))
            .show(ui, |ui| {
                Panel::bottom("kinds")
                    .frame(space(Margin {
                        top: 8,
                        ..Margin::ZERO
                    }))
                    .show_separator_line(false)
                    .show(ui, |ui| self.legend(ui));
                CentralPanel::no_frame().show(ui, |ui| self.draw_map(ui));
            });
        self.dialog(ui.ctx());
        wish
    }

    fn top(&mut self, ui: &mut Ui) -> Option<Wish> {
        let mut wish = None;
        let mut next = None;
        ui.horizontal(|ui| {
            let quiet = self.work.is_none();
            if ui.button(format!("‹ {}", self.text.back)).clicked() {
                wish = Some(Wish::GoBack);
            }
            let up = Button::new(format!("↑ {}", self.text.up));
            if ui.add_enabled(!self.view.is_empty(), up).clicked() {
                next = Some(self.view[..self.view.len() - 1].to_vec());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let again = Button::new(self.text.again);
                if ui.add_enabled(quiet, again).clicked() {
                    wish = Some(Wish::ScanAgain);
                }
                if let Some(disk) = self.disk {
                    let free = self.text.space(disk.free, disk.total);
                    ui.label(RichText::new(free).color(PALE));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(6.0);
                    if let Some(place) = self.way(ui) {
                        next = Some(place);
                    }
                });
            });
        });
        match next {
            Some(place) if place.len() + 1 == self.view.len() => self.go_up(),
            Some(place) => self.open(place),
            None => {}
        }
        wish
    }

    /// The names of the folders on the way to the current one.
    fn way(&self, ui: &mut Ui) -> Option<Place> {
        const MOST: usize = 4;
        let mut next = None;
        let depth = self.view.len();
        ui.spacing_mut().item_spacing.x = 4.0;
        for part in 0..=depth {
            // The first folder and the last ones are the most useful.
            if part > 0 && part + MOST <= depth {
                if part == 1 {
                    ui.label(RichText::new("› …").color(PALE));
                }
                continue;
            }
            let place = &self.view[..part];
            let Some(entry) = self.tree.at(place) else {
                break;
            };
            if part > 0 {
                ui.label(RichText::new("›").color(PALE));
            }
            let color = if part == depth { TEXT } else { PALE };
            let mut name: String = entry.name.chars().take(28).collect();
            if name.len() < entry.name.len() {
                name.push('…');
            }
            let button = Button::new(RichText::new(name).color(color))
                .frame(false)
                .truncate();
            let response = ui.add(button).on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() && part < depth {
                next = Some(place.to_vec());
            }
        }
        next
    }

    fn left(&mut self, ui: &mut Ui) {
        Panel::bottom("about")
            .frame(Frame::new().inner_margin(Margin {
                top: 10,
                ..Margin::ZERO
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.about(ui));
        CentralPanel::no_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, name) in [
                    (Tab::Contents, self.text.contents),
                    (Tab::LargeFiles, self.text.large_files),
                ] {
                    let chosen = self.tab == tab;
                    let color = if chosen { TEXT } else { PALE };
                    let button = Button::new(RichText::new(name).color(color)).fill(if chosen {
                        RAISED
                    } else {
                        BACKGROUND
                    });
                    if ui.add(button).clicked() {
                        self.tab = tab;
                        self.scroll_to_selected = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(self.text.size(self.folder().size)).color(PALE));
                });
            });
            ui.add_space(2.0);
            self.list(ui);
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let rows = self.rows();
        if rows.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(self.text.nothing).color(PALE)));
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let height = ui.available_height();
        let mut area = ScrollArea::vertical()
            .id_salt((&self.view, self.tab == Tab::Contents))
            .auto_shrink(false);
        let selected = self.selected.as_ref().map(|selected| &selected.place);
        let current = selected.and_then(|selected| {
            rows.iter()
                .position(|place| selected.starts_with(place.as_slice()))
        });
        if std::mem::take(&mut self.scroll_to_selected)
            && let Some(row) = current
        {
            let top = row as f32 * ROW;
            let seen = self.scroll;
            // Moves only as far as it is needed to see the row.
            let offset = seen.min(top).max(top + ROW - height);
            area = area.vertical_scroll_offset(offset.max(0.0));
        }
        let mut chosen = None;
        let mut opened = None;
        let mut menu = None;
        let output = area.show_rows(ui, ROW, rows.len(), |ui, visible| {
            for row in visible {
                let place = &rows[row];
                let Some(entry) = self.tree.at(place) else {
                    continue;
                };
                let response = self.row(ui, entry, place, current == Some(row));
                if response.clicked() || response.secondary_clicked() {
                    chosen = Some(place.clone());
                }
                if response.double_clicked() {
                    opened = Some(place.clone());
                }
                response.context_menu(|ui| menu = self.menu(ui, entry, place).or(menu.take()));
            }
        });
        self.scroll = output.state.clamped_offset().y;
        if let Some(place) = chosen {
            self.select(place);
            self.scroll_to_selected = false;
        }
        if let Some(place) = opened {
            self.open(place);
        }
        self.choose(ui.ctx(), menu);
    }

    fn row(&self, ui: &mut Ui, entry: &Entry, place: &[usize], selected: bool) -> Response {
        let size = vec2(ui.available_width(), ROW);
        let (area, response) = ui.allocate_exact_size(size, Sense::click());
        let name = self.name(entry);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let painter = ui.painter_at(area);
        if selected || response.hovered() {
            let fill = if selected { RAISED } else { CARD };
            painter.rect_filled(area.shrink2(vec2(0.0, 1.0)), 8.0, fill);
        }
        let right = area.right() - 12.0;
        let line = area.top() + 15.0;
        let size = self.text.size(entry.size);
        let width = look::write_right(
            &painter,
            pos2(right, line),
            &size,
            look::strong_font(13.0),
            TEXT,
        );
        look::sign(&painter, pos2(area.left() + 18.0, line), entry);
        let left = area.left() + 34.0;
        let room = right - width - 10.0 - left;
        let weak = entry.state == State::Rest || (entry.folder && entry.children.is_empty());
        let color = if weak { PALE } else { TEXT };
        look::write(
            &painter,
            pos2(left, line),
            name,
            look::font(14.0),
            color,
            room,
        );

        let below = area.top() + 32.0;
        if self.tab == Tab::LargeFiles {
            // Where the file is, without the folder that is open.
            let folder = &place[..place.len() - 1];
            let mut path = self.tree.full_path(folder);
            let start = self.tree.full_path(&self.view).len();
            path = path
                .get(start..)
                .unwrap_or_default()
                .trim_matches('\\')
                .to_owned();
            let small = look::font(12.0);
            look::write(
                &painter,
                pos2(left, below),
                &path,
                small,
                PALE,
                right - left,
            );
        } else {
            let all = self.folder().size;
            let share = self.text.share(entry.size, all);
            look::write_right(&painter, pos2(right, below), &share, look::font(12.0), PALE);
            let line = Rect::from_min_max(pos2(left, below - 2.0), pos2(right - 52.0, below + 2.0));
            let part = entry.size as f32 / all.max(1) as f32;
            look::bar(&painter, line, part, look::kind_color(entry.kind));
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn about(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(CARD)
            .corner_radius(10.0)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_height(126.0);
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                if let Some(notice) = &self.notice {
                    let color = if notice.good { TEXT } else { WARNING };
                    ui.label(RichText::new(notice.text).color(color));
                    if notice.good {
                        ui.label(RichText::new(self.text.sure_help).small().color(PALE));
                        ui.add_space(4.0);
                        if ui.button(self.text.open_bin).clicked() {
                            system::open_recycle_bin();
                        }
                    }
                    if notice.good || self.selected.is_none() {
                        return;
                    }
                }
                if matches!(self.work, Some(Work::Recycle { .. })) {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(self.text.moving);
                    });
                    return;
                }
                self.about_selected(ui);
            });
    }

    fn about_selected(&mut self, ui: &mut Ui) {
        let Some((selected, entry)) = self
            .selected
            .as_ref()
            .and_then(|selected| Some((selected, self.tree.at(&selected.place)?)))
        else {
            ui.label(RichText::new(self.text.select_help).color(PALE));
            if self.locked > 0 {
                let locked = self.text.locked_folders(self.locked);
                ui.label(RichText::new(locked).small().color(PALE));
            }
            return;
        };
        let name = RichText::new(self.name(entry)).font(look::strong_font(15.0));
        ui.add(egui::Label::new(name).truncate());
        let mut facts = vec![self.text.size(entry.size)];
        if entry.folder {
            facts.push(self.text.files(entry.files.into()));
        }
        facts.extend(self.text.date(entry.modified));
        ui.label(facts.join(", "));
        if entry.state == State::Rest {
            ui.label(RichText::new(self.text.rest_help).small().color(PALE));
            return;
        }
        let path = RichText::new(&selected.path).small().color(PALE);
        ui.add(egui::Label::new(path).truncate())
            .on_hover_text(&selected.path);
        if entry.state == State::Locked {
            ui.label(RichText::new(self.text.locked).small().color(WARNING));
        }
        ui.add_space(4.0);
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.text.show).clicked() {
                choice = Some(Choice::Show);
            }
            let button = Button::new(self.text.recycle);
            let response = ui.add_enabled(!selected.protected, button);
            if response
                .on_disabled_hover_text(self.text.protected)
                .clicked()
            {
                choice = Some(Choice::Recycle);
            }
        });
        self.choose(ui.ctx(), choice);
    }

    fn menu(&self, ui: &mut Ui, entry: &Entry, place: &[usize]) -> Option<Choice> {
        let mut choice = None;
        if entry.state == State::Rest {
            ui.label(self.text.rest);
            return None;
        }
        if entry.folder && ui.button(self.text.open).clicked() {
            choice = Some(Choice::Open(place.to_vec()));
        }
        if ui.button(self.text.show).clicked() {
            choice = Some(Choice::Show);
        }
        let protected = self
            .selected
            .as_ref()
            .is_none_or(|selected| selected.place != place || selected.protected);
        let button = Button::new(self.text.recycle);
        let response = ui.add_enabled(!protected, button);
        if response
            .on_disabled_hover_text(self.text.protected)
            .clicked()
        {
            choice = Some(Choice::Recycle);
        }
        if choice.is_some() {
            ui.close();
        }
        choice
    }

    /// Acts on what is selected.
    fn choose(&mut self, ctx: &Context, choice: Option<Choice>) {
        match choice {
            Some(Choice::Open(place)) => self.open(place),
            Some(Choice::Show) => self.show_in_explorer(ctx),
            Some(Choice::Recycle) => self.ask_to_recycle(),
            None => {}
        }
    }

    fn legend(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
            ui.spacing_mut().button_padding = vec2(8.0, 5.0);
            for kind in Kind::ALL {
                let size = self.kinds[kind as usize];
                if size == 0 && self.filter != Some(kind) {
                    continue;
                }
                let chosen = self.filter == Some(kind);
                let name = self.text.kind(kind);
                let color = if self.filter.is_none() || chosen {
                    TEXT
                } else {
                    PALE
                };
                let text = RichText::new(format!("    {name}  {}", self.text.size(size)))
                    .size(13.0)
                    .color(color);
                let button = Button::new(text).fill(if chosen { RAISED } else { BACKGROUND });
                let response = ui.add(button);
                let dot = pos2(response.rect.left() + 13.0, response.rect.center().y);
                ui.painter().circle_filled(dot, 5.0, look::kind_color(kind));
                if response.clicked() {
                    self.filter = (!chosen).then_some(kind);
                    // The largest files of one kind are what is looked for.
                    if self.filter.is_some() {
                        self.tab = Tab::LargeFiles;
                    }
                    self.fresh = false;
                }
            }
        });
    }

    fn draw_map(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let response = ui.interact(area, ui.scope_id().with("map"), Sense::click());
        if self.map_area != area {
            self.map_area = area;
            self.map = Map::new(self.folder(), area);
        }
        let under =
            |response: &Response| response.hover_pos().and_then(|point| self.map.under(point));
        let menu_open = response.context_menu_opened();
        let hovered = if menu_open { None } else { under(&response) };
        let clicked = (response.clicked() || response.secondary_clicked())
            .then(|| under(&response))
            .flatten();
        let doubled = response
            .double_clicked()
            .then(|| under(&response))
            .flatten();

        let painter = ui.painter_at(area);
        painter.rect_filled(area, 10.0, CARD);
        if self.map.cells.is_empty() {
            painter.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                self.text.nothing,
                look::font(14.0),
                PALE,
            );
        }
        let selected = self
            .selected
            .as_ref()
            .and_then(|selected| selected.place.strip_prefix(self.view.as_slice()))
            .filter(|place| !place.is_empty())
            .and_then(|place| self.map.find(place));
        let folder = self.folder();
        for (number, cell) in self.map.cells.iter().enumerate() {
            let place = self.map.path(number);
            if let Some(entry) = folder.at(&place) {
                self.draw_cell(&painter, cell, entry, hovered == Some(number));
            }
        }
        if let Some(cell) = selected.map(|number| &self.map.cells[number]) {
            let line = Stroke::new(2.0, TEXT);
            painter.rect_stroke(cell.area, 4.0, line, StrokeKind::Inside);
        }

        let full = |cell: usize| {
            let mut place = self.view.clone();
            place.extend(self.map.path(cell));
            place
        };
        let (clicked, doubled) = (clicked.map(full), doubled.map(full));
        if let Some(entry) = hovered.and_then(|cell| folder.at(&self.map.path(cell))) {
            let place = hovered.map(full).unwrap_or_default();
            response.clone().on_hover_ui_at_pointer(|ui| {
                ui.set_max_width(420.0);
                let name = RichText::new(self.name(entry)).font(look::strong_font(14.0));
                ui.label(name);
                ui.label(format!(
                    "{}, {}",
                    self.text.size(entry.size),
                    self.text.share(entry.size, folder.size)
                ));
                if entry.state != State::Rest {
                    let path = self.tree.full_path(&place);
                    ui.label(RichText::new(path).small().color(PALE));
                }
            });
        }
        if let Some(place) = clicked {
            self.select(place);
        }
        if let Some(mut place) = doubled {
            // A file opens the folder it is in.
            if self.tree.at(&place).is_some_and(|entry| !entry.folder) {
                place.pop();
            }
            if place != self.view {
                self.open(place);
            }
        }
        let mut choice = None;
        response.context_menu(|ui| {
            if let Some(selected) = &self.selected
                && let Some(entry) = self.tree.at(&selected.place)
            {
                choice = self.menu(ui, entry, &selected.place);
            }
        });
        self.choose(ui.ctx(), choice);
    }

    fn draw_cell(&self, painter: &egui::Painter, cell: &Cell, entry: &Entry, hovered: bool) {
        let other = self
            .filter
            .is_some_and(|kind| kind != cell.kind || cell.state != State::Normal);
        let area = cell.area;
        let round = (area.width().min(area.height()) / 4.0).min(4.0);
        if cell.open {
            let step = f32::from(cell.depth.min(6)) * 0.07;
            let fill = look::mix(RAISED, TRACK, step + if hovered { 0.5 } else { 0.0 });
            painter.rect_filled(area, 5.0, fill);
            let left = area.left() + 6.0;
            let line = area.top() + HEADER / 2.0 + 0.5;
            let size = self.text.size(entry.size);
            let mut room = area.width() - 12.0;
            if room > 150.0 {
                let right = pos2(area.right() - 6.0, line);
                room -= look::write_right(painter, right, &size, look::font(12.0), PALE) + 8.0;
            }
            let font = look::strong_font(12.0);
            look::write(
                painter,
                pos2(left, line),
                self.name(entry),
                font,
                TEXT,
                room,
            );
            return;
        }
        let strength = match cell.state {
            _ if other => 0.14,
            State::Rest => 0.12,
            _ if cell.folder => 0.36,
            _ => 0.52,
        };
        let color = look::kind_color(cell.kind);
        let strength = if hovered { strength + 0.14 } else { strength };
        painter.rect_filled(area, round, look::mix(BACKGROUND, color, strength));
        if area.width() < 44.0 || area.height() < 18.0 {
            return;
        }
        let text = if other { PALE } else { TEXT };
        let room = area.width() - 12.0;
        let two = area.height() >= 38.0;
        let line = if two {
            area.top() + 13.0
        } else {
            area.center().y
        };
        let left = area.left() + 6.0;
        let name = self.name(entry);
        look::write(
            painter,
            pos2(left, line),
            name,
            look::font(12.5),
            text,
            room,
        );
        if two {
            let size = self.text.size(entry.size);
            let small = look::font(11.5);
            let color = look::mix(BACKGROUND, text, 0.72);
            let galley = look::line(painter, &size, small, color, f32::INFINITY);
            // A part of a number would be misleading.
            if galley.size().x <= room {
                painter.galley(pos2(left, line + 8.0), galley, color);
            }
        }
    }

    fn dialog(&mut self, ctx: &Context) {
        if !self.asking {
            return;
        }
        let Some((selected, entry)) = self
            .selected
            .as_ref()
            .and_then(|selected| Some((selected, self.tree.at(&selected.place)?)))
        else {
            self.asking = false;
            return;
        };
        let mut answer = None;
        let frame = Frame::popup(&ctx.global_style())
            .fill(CARD)
            .corner_radius(12.0)
            .inner_margin(Margin::same(20));
        let modal = Modal::new(Id::unique("sure")).frame(frame).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(self.text.sure).font(look::strong_font(18.0)));
            ui.label(RichText::new(&*entry.name).font(look::strong_font(14.0)));
            let mut facts = self.text.size(entry.size);
            if entry.folder {
                facts = format!("{facts}, {}", self.text.files(entry.files.into()));
            }
            ui.label(facts);
            ui.label(RichText::new(&selected.path).small().color(PALE));
            if selected.program {
                ui.label(RichText::new(self.text.programs_help).color(WARNING));
            }
            ui.label(RichText::new(self.text.sure_help).color(PALE));
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 32.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let button =
                        Button::new(self.text.recycle).fill(look::mix(BACKGROUND, ACCENT, 0.5));
                    if ui.add(button).clicked() {
                        answer = Some(true);
                    }
                    let cancel = ui.button(self.text.cancel);
                    // Enter does not remove anything by accident.
                    if ctx.memory(|memory| memory.focused().is_none()) {
                        cancel.request_focus();
                    }
                    if cancel.clicked() {
                        answer = Some(false);
                    }
                },
            );
        });
        if modal.should_close() {
            answer = answer.or(Some(false));
        }
        if let Some(answer) = answer {
            self.asking = false;
            ctx.memory_mut(|memory| memory.stop_text_input());
            if answer {
                self.recycle(ctx);
            }
        }
    }
}

enum Choice {
    Open(Place),
    Show,
    Recycle,
}

/// Room for something in the middle of the window.
pub fn in_the_middle(ui: &mut Ui, width: f32, height: f32, add: impl FnOnce(&mut Ui)) {
    let room = ui.available_rect_before_wrap();
    let size = vec2(width.min(room.width() - 32.0), height.min(room.height()));
    let area = Rect::from_center_size(room.center(), size);
    ui.scope_builder(UiBuilder::new().max_rect(area), add);
}
