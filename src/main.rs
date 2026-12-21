//! Sizeling shows what takes the space on a disk: a list of folders and a map of rectangles.

// No console window behind the program.
#![windows_subsystem = "windows"]

mod app;
mod browser;
mod demo;
mod locale;
mod look;
mod scan;
mod snapshot;
mod system;
mod tree;
mod treemap;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use eframe::NativeOptions;
use eframe::egui::{IconData, SystemTheme, ViewportBuilder, ViewportCommand, vec2};

use crate::app::{App, Demo};
use crate::locale::Language;

/// Shows what takes the space on a disk.
#[derive(Parser)]
#[command(version)]
struct Options {
    /// Look into this folder or disk right away
    path: Option<PathBuf>,

    /// Language of the program (default: the language of the system)
    #[arg(long, value_enum)]
    lang: Option<Language>,

    /// Show an invented disk
    #[arg(long, hide = true, value_enum)]
    demo: Option<Demo>,

    /// Save a picture of the window to this file and exit
    #[arg(long, hide = true, value_name = "FILE")]
    snapshot: Option<PathBuf>,
}

fn icon() -> Option<IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    Some(IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

fn main() -> ExitCode {
    system::use_parent_console();
    let options = Options::parse();
    let text = locale::text(options.lang);
    let mut viewport = ViewportBuilder::default()
        .with_inner_size(vec2(1160.0, 740.0))
        .with_min_inner_size(vec2(760.0, 480.0));
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    let window = NativeOptions {
        viewport,
        centered: true,
        ..NativeOptions::default()
    };
    let result = eframe::run_native(
        "Sizeling",
        window,
        Box::new(move |creation| {
            let ctx = &creation.egui_ctx;
            ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Dark));
            let app = App::new(ctx, text, options.path, options.demo, options.snapshot);
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            system::show_error(&format!("{}\n\n{error}", text.no_graphics));
            ExitCode::FAILURE
        }
    }
}
