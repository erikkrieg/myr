use crate::terminal::Session;
use anyhow::{Context, Result, ensure};
use std::{
    env,
    fmt::Write,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};
use vt100::{Cell, Color, Screen};

pub fn folder(path: &Path) -> Result<PathBuf> {
    let root = env::current_dir()?.canonicalize()?;
    if !path.exists() {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()?;
        ensure!(
            !parent.starts_with(&root),
            "captures must stay outside the checkout"
        );
        fs::create_dir(path)?;
    }
    let folder = path.canonicalize()?;
    ensure!(
        !folder.starts_with(root) && fs::read_dir(&folder)?.next().is_none(),
        "use a new or empty directory outside the checkout"
    );
    Ok(folder)
}

pub fn save(ui: &Session, output: Option<&Path>, name: &str) -> Result<()> {
    let Some(dir) = output else { return Ok(()) };
    let fonts = PathBuf::from(
        env::var_os("MYR_CAPTURE_FONT_DIR").context("use nix develop for the capture fonts")?,
    );
    for suffix in ["", "-Bold", "-Oblique", "-BoldOblique"] {
        ensure!(
            fonts.join(format!("DejaVuSansMono{suffix}.ttf")).is_file(),
            "missing font in {}",
            fonts.display()
        );
    }
    let mut svg = tempfile::Builder::new().suffix(".svg").tempfile()?;
    svg.write_all(render(ui.screen())?.as_bytes())?;
    let png = tempfile::Builder::new().suffix(".png").tempfile_in(dir)?;
    let status = Command::new("resvg")
        .args(["--zoom", "3", "--skip-system-fonts", "--use-fonts-dir"])
        .arg(fonts)
        .arg(svg.path())
        .arg(png.path())
        .status()?;
    ensure!(status.success(), "render {name}: {status}");
    png.persist_noclobber(dir.join(format!("{name}.png")))?;
    fs::File::create_new(dir.join(format!("{name}.txt")))?.write_all(ui.text().as_bytes())?;
    Ok(())
}

const BASE: [u32; 16] = [
    0x171621, 0xff6f80, 0x6eed98, 0xdedb70, 0xb99afa, 0xee77cc, 0x71c8dc, 0xdedce4, 0x555363,
    0xff97a4, 0x96f6b6, 0xffee90, 0xd3bfff, 0xff99df, 0x93e3f6, 0xeeeeee,
];

fn color(value: Color, default: u32) -> u32 {
    match value {
        Color::Default => default,
        Color::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        Color::Idx(index @ 0..=15) => BASE[index as usize],
        Color::Idx(index @ 16..=231) => {
            let n = index - 16;
            let level = |i: u8| if i == 0 { 0 } else { 55 + 40 * i };
            u32::from_be_bytes([0, level(n / 36), level(n / 6 % 6), level(n % 6)])
        }
        Color::Idx(index) => u32::from(8 + 10 * (index - 232)) * 0x010101,
    }
}

fn colors(cell: &Cell) -> (u32, u32) {
    let mut fg = color(cell.fgcolor(), BASE[7]);
    let bg = color(cell.bgcolor(), BASE[0]);
    if cell.dim() {
        fg = u32::from_be_bytes(fg.to_be_bytes().map(|c| (f32::from(c) * 0.66) as u8));
    }
    if cell.inverse() { (bg, fg) } else { (fg, bg) }
}

// Font side bearings leave seams between adjacent box-drawing glyphs.
fn border(glyph: &str) -> Option<&'static str> {
    Some(match glyph {
        "─" => "M0 11H10",
        "│" => "M5 0V22",
        "┌" => "M5 22V11H10",
        "┐" => "M0 11H5V22",
        "└" => "M5 0V11H10",
        "┘" => "M0 11H5V0",
        "├" => "M5 0V22M5 11H10",
        "┤" => "M5 0V22M0 11H5",
        "┬" => "M0 11H10M5 11V22",
        "┴" => "M0 11H10M5 0V11",
        "┼" => "M0 11H10M5 0V22",
        "═" => "M0 9H10M0 13H10",
        "║" => "M3 0V22M7 0V22",
        "╔" => "M3 22V9H10M7 22V13H10",
        "╗" => "M0 9H7V22M0 13H3V22",
        "╚" => "M3 0V13H10M7 0V9H10",
        "╝" => "M0 13H7V0M0 9H3V0",
        _ => return None,
    })
}

fn render(screen: &Screen) -> Result<String> {
    let (rows, cols) = screen.size();
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><rect width="100%" height="100%" fill="#171621"/>"##,
        cols * 10 + 20,
        rows * 22 + 20
    );
    let mut glyphs = String::from(r#"<g font-family="DejaVu Sans Mono" font-size="16">"#);
    for row in 0..rows {
        for col in 0..cols {
            let cell = screen.cell(row, col).unwrap();
            let (x, y) = (10 + 10 * col, 10 + 22 * row);
            let (fg, bg) = colors(cell);
            if bg != BASE[0] {
                write!(
                    svg,
                    r##"<rect x="{x}" y="{y}" width="10" height="22" fill="#{bg:06x}"/>"##
                )?;
            }
            let content = cell.contents();
            if content.is_empty() || cell.is_wide_continuation() {
                continue;
            }
            let weight = if cell.bold() { "bold" } else { "normal" };
            let style = if cell.italic() { "italic" } else { "normal" };
            if let Some(path) = border(content) {
                write!(
                    glyphs,
                    r##"<path d="{path}" transform="translate({x} {y})" stroke="#{fg:06x}" fill="none"/>"##
                )?;
                continue;
            }
            let block = match content {
                "█" => Some((0., 0., 10., 22.)),
                "▀" => Some((0., 0., 10., 11.)),
                "▐" => Some((5., 0., 5., 22.)),
                _ => content.chars().next().and_then(|c| match c {
                    '▁'..='▇' => {
                        let h = (c as u32 - 0x2580) as f32 * 2.75;
                        Some((0., 22. - h, 10., h))
                    }
                    '▉'..='▏' => Some((0., 0., (0x2590 - c as u32) as f32 * 1.25, 22.)),
                    _ => None,
                }),
            };
            if let Some((dx, dy, w, h)) = block {
                write!(
                    glyphs,
                    r##"<rect x="{}" y="{}" width="{w}" height="{h}" fill="#{fg:06x}"/>"##,
                    f32::from(x) + dx,
                    f32::from(y) + dy
                )?;
            } else {
                let text = content
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                write!(
                    glyphs,
                    r##"<text x="{x}" y="{}" fill="#{fg:06x}" font-weight="{weight}" font-style="{style}">{text}</text>"##,
                    y + 16
                )?;
            }
            if cell.underline() {
                write!(
                    glyphs,
                    r##"<rect x="{x}" y="{}" width="10" height="1" fill="#{fg:06x}"/>"##,
                    y + 17
                )?;
            }
        }
    }
    write!(svg, "{glyphs}</g></svg>")?;
    Ok(svg)
}
