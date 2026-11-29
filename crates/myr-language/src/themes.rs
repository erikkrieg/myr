//! Loading reusable JSON5 palettes is separate from pure theme validation.
use crate::{Error, Source, parse_options, read_text};
use myr_layout::{
    Setting,
    theme::{Palette, ThemeSource},
};
use std::path::{Path, PathBuf};

pub fn path(file: &Setting<String>) -> Result<PathBuf, Error> {
    let value = &file.value;
    if value == "~" || value.starts_with("~/") {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| Error::new(&file.source, "Cannot expand ~ without HOME"))?;
        return Ok(PathBuf::from(home).join(value.strip_prefix("~/").unwrap_or("")));
    }
    let path = Path::new(value);
    if path.is_absolute() {
        return Ok(path.into());
    }
    let source = source_path(&file.source)?;
    Ok(source.parent().unwrap_or(Path::new(".")).join(path))
}
fn source_path(source: &Source) -> Result<PathBuf, Error> {
    let Some(uri) = source.name.strip_prefix("file://") else {
        return Ok(PathBuf::from(&source.name));
    };
    let uri = uri.strip_prefix("localhost").unwrap_or(uri);
    if !uri.starts_with('/') {
        return Err(Error::new(source, "Theme files require a local file URI"));
    }
    let mut bytes = vec![];
    let mut input = uri.bytes();
    while let Some(byte) = input.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let hex = [input.next(), input.next()];
        let digits = hex.map(|b| b.and_then(|b| char::from(b).to_digit(16)));
        let [Some(a), Some(b)] = digits else {
            return Err(Error::new(source, "Invalid percent escape in file URI"));
        };
        bytes.push((a * 16 + b) as u8);
    }
    String::from_utf8(bytes)
        .map(PathBuf::from)
        .map_err(|_| Error::new(source, "File URI must be UTF-8"))
}

/// A file contains `{ base: 'lavender', colors: { accent: '#f080cb' } }`.
/// File references are resolved from the declaring config, never from the editor draft.
pub fn load(source: &ThemeSource) -> Result<Palette, Error> {
    match source {
        ThemeSource::Palette(palette) => Ok(*palette),
        ThemeSource::File(file) => {
            let path = path(file)?;
            let result = read_text(&path).and_then(|text| {
                Palette::from_options(&parse_options(&path.display().to_string(), &text)?)
            });
            result.map_err(|error| error.related(&file.source))
        }
    }
}
