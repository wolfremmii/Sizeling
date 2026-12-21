//! Saves a picture of the window for the page of the project.

use std::fs::File;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use eframe::egui::{ColorImage, Context, ViewportCommand};

/// The window needs a few frames to get its size and its fonts.
const WAIT: u32 = 12;

pub struct Snapshot {
    path: PathBuf,
    frames: u32,
}

impl Snapshot {
    pub fn new(path: PathBuf) -> Self {
        Self { path, frames: 0 }
    }

    pub fn step(&mut self, ctx: &Context) {
        self.frames += 1;
        if self.frames == WAIT {
            let path = self.path.clone();
            let window = ctx.clone();
            ctx.request_screenshot(move |image| {
                if let Err(error) = save(&path, &image) {
                    eprintln!("{error}");
                }
                window.send_viewport_cmd(ViewportCommand::Close);
            });
        }
        ctx.request_repaint();
    }
}

fn save(path: &Path, image: &ColorImage) -> io::Result<()> {
    let [width, height] = image.resolution().map(|side| side as u32);
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    let pixels: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()])
        .collect();
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    Ok(())
}
