//! Loading reusable JSON5 palettes is separate from pure theme validation.
use crate::{Error, Source, parse_options, read_text};
use myr_layout::{
    Setting,
    theme::{Palette, ThemeSource},
};
use std::path::{Path, PathBuf};

/// Resolves a palette path without opening the file. Absolute paths pass through,
/// and relative paths start in the directory of the declaring configuration.
///
/// Expanding `~` or `~/` requires `HOME`. A relative path also fails if the
/// declaring `file:` URI is invalid or refers to a remote host.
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

/// Decode a local file URI or retain a declaring path without following symlinks.
pub fn source_path(source: &Source) -> Result<PathBuf, Error> {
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

/// Advisory contrast checks for custom themes, including referenced palette files.
/// Invalid definitions are left to validation; terminal-owned colors remain unknown.
pub fn warnings(settings: &myr_layout::Options) -> Vec<crate::Warning> {
    let mut warnings = Vec::new();
    let Some(definitions) = settings.optional("themes") else {
        return warnings;
    };
    let Ok(definitions) = definitions.fields() else {
        return warnings;
    };
    for (name, definition) in definitions {
        let (options, reference) = if let Some(file) = definition.optional("file") {
            let Ok(file) = file.string() else {
                continue;
            };
            let Ok(path) = path(&file) else {
                continue;
            };
            let Ok(text) = read_text(&path) else {
                continue;
            };
            let Ok(options) = parse_options(&path.display().to_string(), &text) else {
                continue;
            };
            (options, Some(file.source))
        } else {
            (definition.clone(), None)
        };
        let Ok(palette) = Palette::from_options(&options) else {
            continue;
        };
        for warning in palette.contrast_warnings() {
            let key = warning.accent;
            let surface = warning.surface;
            let accent_source = options.path(&["colors", key]).ok().map(|o| &o.source);
            let surface_source = options.path(&["colors", surface]).ok().map(|o| &o.source);
            let source = accent_source
                .or(surface_source)
                .unwrap_or(&options.source)
                .clone();
            let related = surface_source
                .filter(|s| **s != source)
                .cloned()
                .into_iter()
                .chain(reference.clone())
                .collect();
            warnings.push(crate::Warning {
                source,
                message: format!("Theme {name:?}: {key} has {:.2}:1 contrast against {surface}; recommended minimum is {}:1. The theme remains usable.", warning.ratio, Palette::ACCENT_CONTRAST),
                related,
            });
        }
    }
    warnings
}
