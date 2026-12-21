//! The window: the choice of a disk, the search and the result.

use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, CentralPanel, Context, CursorIcon, Frame, Key, Layout, Margin, Rect, RichText,
    Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2,
};

use crate::browser::{Browser, Tab, Wish, in_the_middle};
use crate::demo;
use crate::locale::Text;
use crate::look::{self, ACCENT, BACKGROUND, CARD, PALE, RAISED, TEXT, WARNING};
use crate::scan::Scan;
use crate::snapshot::Snapshot;
use crate::system::{self, Disk, Space};

const DISK: f32 = 84.0;

enum Page {
    Start,
    Scanning {
        scan: Scan,
        path: PathBuf,
        /// Taken space, if it is a whole disk.
        expected: Option<u64>,
    },
    Result(Box<Browser>),
}

/// A page of an invented disk.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Demo {
    Start,
    Map,
    Files,
    Folder,
    Delete,
}

pub struct App {
    text: &'static Text,
    page: Page,
    disks: Vec<Disk>,
    /// The dialog of Windows is open.
    chooser: Option<Receiver<Option<PathBuf>>>,
    error: Option<String>,
    demo: bool,
    snapshot: Option<Snapshot>,
}

impl App {
    pub fn new(
        ctx: &Context,
        text: &'static Text,
        path: Option<PathBuf>,
        demo: Option<Demo>,
        snapshot: Option<PathBuf>,
    ) -> Self {
        look::set_up(ctx);
        let mut app = Self {
            text,
            page: Page::Start,
            disks: Vec::new(),
            chooser: None,
            error: None,
            demo: demo.is_some(),
            snapshot: snapshot.map(Snapshot::new),
        };
        if let Some(demo) = demo {
            app.show_demo(demo);
        } else if let Some(path) = path {
            app.scan(ctx, path);
        } else {
            app.disks = system::disks();
        }
        app
    }

    fn show_demo(&mut self, demo: Demo) {
        self.disks = demo::disks();
        if demo == Demo::Start {
            return;
        }
        let mut browser = Browser::new(self.text, "C:\\".into(), demo::outcome());
        browser.invented = true;
        match demo {
            Demo::Files => browser.tab = Tab::LargeFiles,
            Demo::Folder => browser.open_names(&["Users", "Alex"]),
            Demo::Delete => {
                browser.open_names(&["Users", "Alex", "Downloads"]);
                browser.select_names(&["Users", "Alex", "Downloads", "old-backup.zip"]);
                browser.ask_to_recycle();
            }
            _ => {}
        }
        self.page = Page::Result(Box::new(browser));
    }

    fn go_back(&mut self) {
        self.page = Page::Start;
        if !self.demo {
            self.disks = system::disks();
        }
    }

    fn scan(&mut self, ctx: &Context, path: PathBuf) {
        // A file stands for the folder it is in.
        let path = match path.parent() {
            Some(folder) if path.is_file() => folder.to_owned(),
            _ => path,
        };
        self.error = None;
        if self.demo {
            return self.show_demo(Demo::Map);
        }
        let is_disk = path.has_root() && path.parent().is_none();
        let taken = |space: Space| space.total - space.free;
        let expected = is_disk
            .then(|| system::space(&path.to_string_lossy()).map(taken))
            .flatten();
        let repaint = ctx.clone();
        self.page = Page::Scanning {
            scan: Scan::start(path.clone(), move || repaint.request_repaint()),
            path,
            expected,
        };
    }

    fn choose_folder(&mut self, ctx: &Context) {
        if self.chooser.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(system::choose_folder());
            ctx.request_repaint();
        });
        self.chooser = Some(receiver);
    }

    fn look_after(&mut self, ctx: &Context) {
        if let Some(chooser) = &self.chooser {
            match chooser.try_recv() {
                Ok(path) => {
                    self.chooser = None;
                    if let Some(path) = path {
                        self.scan(ctx, path);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.chooser = None,
            }
        }
        let dropped = ctx.input(|input| {
            let files = &input.raw.dropped_files;
            files.first().map(|file| file.path().to_owned())
        });
        if let Some(path) = dropped
            && matches!(self.page, Page::Start)
        {
            self.scan(ctx, path);
        }
        if let Page::Scanning { scan, path, .. } = &self.page
            && let Some(result) = scan.take()
        {
            match result {
                Ok(outcome) => {
                    let browser = Browser::new(self.text, path.clone(), outcome);
                    self.page = Page::Result(Box::new(browser));
                }
                Err(error) => {
                    let path = path.display();
                    let text = self.text.not_scanned;
                    self.error = Some(format!("{text}: {path}\n{}", error.trim()));
                    self.go_back();
                }
            }
        }
    }

    fn start_page(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let rows = self.disks.len().min(4) as f32;
        let height = 170.0 + rows * (DISK + 10.0) + if self.error.is_some() { 60.0 } else { 0.0 };
        in_the_middle(ui, 520.0, height, |ui| {
            ui.heading(self.text.question);
            ui.add_space(14.0);
            let room = ui.available_height() - 96.0;
            ScrollArea::vertical().max_height(room).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                for disk in &self.disks {
                    if disk_card(ui, self.text, disk) {
                        chosen = Some(PathBuf::from(&disk.path));
                    }
                }
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(self.text.choose_folder).clicked() {
                    self.choose_folder(ui.ctx());
                }
                ui.label(RichText::new(self.text.drop_folder).color(PALE));
            });
            if let Some(error) = &self.error {
                ui.add_space(8.0);
                ui.label(RichText::new(error).color(WARNING));
            }
        });
        if let Some(path) = chosen {
            self.scan(ui.ctx(), path);
        }
    }

    fn scan_page(&mut self, ui: &mut Ui) {
        let Page::Scanning {
            scan,
            path,
            expected,
        } = &self.page
        else {
            return;
        };
        let mut stop = ui.input(|input| input.key_pressed(Key::Escape));
        in_the_middle(ui, 520.0, 170.0, |ui| {
            let progress = &scan.progress;
            let (files, bytes) = (progress.files.load(Relaxed), progress.bytes.load(Relaxed));
            let title = format!("{} {}", self.text.scanning, path.display());
            let title = RichText::new(title).font(look::strong_font(22.0));
            ui.add(egui::Label::new(title).truncate());
            ui.add_space(10.0);
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
            if let Some(expected) = expected {
                // Some folders are closed, so the end comes a little earlier than 100%.
                let part = bytes as f32 / (*expected).max(1) as f32;
                look::bar(ui.painter(), area, part.min(1.0), ACCENT);
            } else {
                // How much there is is not known, so a part of the line just moves.
                let time = ui.input(|input| input.time) as f32;
                look::bar(ui.painter(), area, 0.0, ACCENT);
                let width = area.width() * 0.25;
                let left = area.left() + (area.width() - width) * (0.5 - 0.5 * (time * 2.0).cos());
                let moving = Rect::from_min_size(pos2(left, area.top()), vec2(width, 6.0));
                ui.painter().rect_filled(moving, 3.0, ACCENT);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(self.text.files(files));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(self.text.size(bytes));
                });
            });
            let folder = progress.folder.lock().unwrap().clone();
            let folder = RichText::new(system::usual_path(&folder))
                .small()
                .color(PALE);
            ui.add(egui::Label::new(folder).truncate());
            ui.add_space(8.0);
            stop |= ui.button(self.text.stop).clicked();
        });
        ui.ctx().request_repaint_after(Duration::from_millis(50));
        if stop {
            self.go_back();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.look_after(&ctx);
        match &mut self.page {
            Page::Result(browser) => match browser.show(ui) {
                Some(Wish::GoBack) => self.go_back(),
                Some(Wish::ScanAgain) => {
                    let path = browser.path.clone();
                    self.scan(&ctx, path);
                }
                None => {}
            },
            _ => {
                let frame = Frame::new().fill(BACKGROUND).inner_margin(Margin::same(16));
                CentralPanel::default().frame(frame).show(ui, |ui| {
                    if matches!(self.page, Page::Start) {
                        self.start_page(ui);
                    } else {
                        self.scan_page(ui);
                    }
                });
            }
        }
        if let Some(snapshot) = &mut self.snapshot
            && !matches!(self.page, Page::Scanning { .. })
        {
            snapshot.step(&ctx);
        }
    }
}

fn disk_card(ui: &mut Ui, text: &Text, disk: &Disk) -> bool {
    let size = vec2(ui.available_width(), DISK);
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    let kind = if disk.removable {
        text.removable_disk
    } else {
        text.local_disk
    };
    let label = if disk.label.is_empty() {
        kind
    } else {
        &disk.label
    };
    let name = format!("{label} ({})", disk.path.trim_end_matches('\\'));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let painter = ui.painter_at(area);
    let hot = response.hovered() || response.has_focus();
    painter.rect_filled(area, 12.0, if hot { RAISED } else { CARD });
    let taken = disk.space.total.saturating_sub(disk.space.free);
    let part = taken as f32 / disk.space.total as f32;
    // A disk that is almost full stands out.
    let color = if part > 0.9 { WARNING } else { ACCENT };
    look::disk(&painter, pos2(area.left() + 36.0, area.center().y), color);
    let (left, right) = (area.left() + 70.0, area.right() - 18.0);
    let line = area.top() + 24.0;
    let space = text.space(disk.space.free, disk.space.total);
    let width = look::write_right(&painter, pos2(right, line), &space, look::font(13.0), PALE);
    let room = right - width - 12.0 - left;
    let font = look::strong_font(15.0);
    look::write(&painter, pos2(left, line), &name, font, TEXT, room);
    let bar = Rect::from_min_max(
        pos2(left, area.bottom() - 32.0),
        pos2(right, area.bottom() - 24.0),
    );
    look::bar(&painter, bar, part, color);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    fn window(demo: Demo) -> Harness<'static, App> {
        let text = crate::locale::text(Some(crate::locale::Language::En));
        let mut window = Harness::builder()
            .with_size(vec2(1160.0, 740.0))
            .build_eframe(move |creation| {
                App::new(&creation.egui_ctx, text, None, Some(demo), None)
            });
        window.run();
        window
    }

    /// Clicks the row of the list. Folders on the way have the same names, but are higher.
    fn click(window: &mut Harness<'static, App>, name: &str) {
        window.get_by_label(name).click();
        window.run();
    }

    #[test]
    fn opens_a_disk() {
        let mut window = window(Demo::Start);
        window.get_by_label("Library (D:)");
        click(&mut window, "Local disk (C:)");
        window.get_by_label("Users");
        click(&mut window, "‹ Disks");
        window.get_by_label("What takes the space?");
    }

    #[test]
    fn walks_through_folders() {
        let mut window = window(Demo::Map);
        click(&mut window, "Games");
        window.get_by_label(r"C:\Games");
        window.key_press(Key::Enter);
        window.run();
        window.get_by_label("Quiet Valley");
        // The folder stays chosen on the way back.
        window.key_press(Key::Backspace);
        window.run();
        window.get_by_label(r"C:\Games");
        window.key_press(Key::ArrowDown);
        window.run();
        window.get_by_label(r"C:\Windows");
    }

    #[test]
    fn finds_large_files_of_a_kind() {
        let mut window = window(Demo::Map);
        assert!(window.query_by_label("Panorama.psd").is_none());
        window.get_by_label_contains("Pictures  ").click();
        window.run();
        window.get_by_label("Panorama.psd");
        assert!(window.query_by_label("Mountain trip.mp4").is_none());
        window.key_press(Key::Escape);
        window.run();
        window.get_by_label("Mountain trip.mp4");
    }

    #[test]
    fn asks_before_removing() {
        let mut window = window(Demo::Delete);
        window.get_by_label("Move to the Recycle Bin?");
        // Enter presses the button with the focus, and it must be the safe one.
        window.key_press(Key::Enter);
        window.run();
        assert!(window.query_by_label("Move to the Recycle Bin?").is_none());
        // In the list and in the card below it.
        assert_eq!(window.get_all_by_label("old-backup.zip").count(), 2);

        window.key_press(Key::Delete);
        window.run();
        window.get_by_label("Move to the Recycle Bin?");
        window
            .get_all_by_label("Move to Recycle Bin")
            .last()
            .unwrap()
            .click();
        for _ in 0..50 {
            window.step();
            thread::sleep(Duration::from_millis(5));
        }
        window.get_by_label("Moved to the Recycle Bin");
        assert!(window.query_by_label("old-backup.zip").is_none());
        // The folder that was open is still open.
        window.get_by_label("system-image.iso");
    }

    #[test]
    fn does_not_ask_about_important_folders() {
        let mut window = window(Demo::Map);
        click(&mut window, "Windows");
        window.key_press(Key::Delete);
        window.run();
        assert!(window.query_by_label("Move to the Recycle Bin?").is_none());
    }
}
