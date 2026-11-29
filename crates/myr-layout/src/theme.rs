//! Renderer-independent theme colors and configuration; no filesystem access.
use crate::{Error, Options, Setting, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeColor {
    Reset,
    Ansi(u8),
    Indexed(u8),
    Rgb(u8, u8, u8),
}
impl ThemeColor {
    pub fn parse(value: &Options) -> Result<Self, Error> {
        if let Value::Number(number) = &value.value {
            let unsigned = number.strip_prefix('+').unwrap_or(number);
            let parsed = if let Some(hex) = unsigned
                .strip_prefix("0x")
                .or_else(|| unsigned.strip_prefix("0X"))
            {
                u8::from_str_radix(hex, 16)
            } else {
                unsigned.parse::<u8>()
            };
            return parsed
                .map(Self::Indexed)
                .map_err(|_| value.error("Indexed color must be an integer from 0 to 255"));
        }
        let text = value.string()?.value;
        if text == "default" {
            return Ok(Self::Reset);
        }
        const ANSI: [&str; 16] = [
            "black",
            "red",
            "green",
            "yellow",
            "blue",
            "magenta",
            "cyan",
            "gray",
            "darkGray",
            "lightRed",
            "lightGreen",
            "lightYellow",
            "lightBlue",
            "lightMagenta",
            "lightCyan",
            "white",
        ];
        if let Some(index) = ANSI.iter().position(|name| *name == text) {
            return Ok(Self::Ansi(index as u8));
        }
        if let Some(hex) = text.strip_prefix('#')
            && hex.len() == 6
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            let rgb = u32::from_str_radix(hex, 16).expect("Six hexadecimal digits");
            return Ok(Self::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
        }
        Err(value
            .error("Expected #RRGGBB, an ANSI color name, 'default', or an indexed color (0–255)"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinTheme {
    Terminal,
    Lavender,
    Slate,
    Paper,
}
impl BuiltinTheme {
    pub const ALL: [Self; 4] = [Self::Terminal, Self::Lavender, Self::Slate, Self::Paper];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Lavender => "lavender",
            Self::Slate => "slate",
            Self::Paper => "paper",
        }
    }
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.name() == name)
    }
    pub const fn palette(self) -> Palette {
        use ThemeColor::*;
        match self {
            Self::Terminal => Palette {
                text: Reset,
                background: Reset,
                muted: Reset,
                accent: Ansi(5),
                positive: Ansi(2),
                negative: Ansi(1),
                warning: Ansi(3),
                chart: Ansi(4),
                busy: Ansi(4),
                focus: Rgb(43, 39, 63),
                code_key: Ansi(6),
                code_string: Ansi(2),
                code_number: Ansi(3),
                code_literal: Ansi(5),
            },
            Self::Lavender => Palette {
                text: Rgb(230, 224, 240),
                background: Rgb(24, 22, 34),
                muted: Rgb(193, 183, 208),
                accent: Rgb(240, 128, 203),
                positive: Rgb(124, 221, 164),
                negative: Rgb(255, 130, 146),
                warning: Rgb(242, 205, 134),
                chart: Rgb(185, 160, 243),
                busy: Rgb(185, 160, 243),
                focus: Rgb(53, 48, 71),
                code_key: Rgb(161, 220, 230),
                code_string: Rgb(155, 216, 173),
                code_number: Rgb(234, 194, 138),
                code_literal: Rgb(215, 166, 239),
            },
            Self::Slate => Palette {
                text: Rgb(225, 233, 242),
                background: Rgb(23, 33, 45),
                muted: Rgb(175, 191, 206),
                accent: Rgb(117, 200, 231),
                positive: Rgb(139, 214, 171),
                negative: Rgb(241, 140, 156),
                warning: Rgb(237, 199, 141),
                chart: Rgb(138, 175, 241),
                busy: Rgb(117, 200, 231),
                focus: Rgb(44, 64, 84),
                code_key: Rgb(117, 200, 231),
                code_string: Rgb(139, 214, 171),
                code_number: Rgb(237, 199, 141),
                code_literal: Rgb(200, 172, 235),
            },
            Self::Paper => Palette {
                text: Rgb(41, 43, 56),
                background: Rgb(245, 241, 233),
                muted: Rgb(98, 98, 115),
                accent: Rgb(110, 67, 163),
                positive: Rgb(34, 107, 66),
                negative: Rgb(178, 45, 73),
                warning: Rgb(137, 87, 0),
                chart: Rgb(49, 94, 168),
                busy: Rgb(110, 67, 163),
                focus: Rgb(222, 215, 235),
                code_key: Rgb(34, 99, 117),
                code_string: Rgb(53, 99, 47),
                code_number: Rgb(133, 81, 31),
                code_literal: Rgb(128, 76, 159),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub text: ThemeColor,
    pub background: ThemeColor,
    pub muted: ThemeColor,
    pub accent: ThemeColor,
    pub positive: ThemeColor,
    pub negative: ThemeColor,
    pub warning: ThemeColor,
    pub chart: ThemeColor,
    pub busy: ThemeColor,
    pub focus: ThemeColor,
    pub code_key: ThemeColor,
    pub code_string: ThemeColor,
    pub code_number: ThemeColor,
    pub code_literal: ThemeColor,
}
impl Palette {
    pub const KEYS: &'static [&'static str] = &[
        "text",
        "background",
        "muted",
        "accent",
        "positive",
        "negative",
        "warning",
        "chart",
        "busy",
        "focus",
        "codeKey",
        "codeString",
        "codeNumber",
        "codeLiteral",
    ];
    pub fn from_options(options: &Options) -> Result<Self, Error> {
        options.only(&["base", "colors"])?;
        let base = match options.optional("base") {
            Some(value) => BuiltinTheme::named(&value.string()?.value).ok_or_else(|| {
                value.error(
                    "Theme base must name a built-in theme: terminal, lavender, slate, paper",
                )
            })?,
            None => BuiltinTheme::Terminal,
        };
        let mut palette = base.palette();
        if let Some(colors) = options.optional("colors") {
            colors.only(Self::KEYS)?;
            if let Some(value) = colors.optional("text") {
                palette.text = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("background") {
                palette.background = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("muted") {
                palette.muted = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("accent") {
                palette.accent = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("positive") {
                palette.positive = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("negative") {
                palette.negative = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("warning") {
                palette.warning = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("chart") {
                palette.chart = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("busy") {
                palette.busy = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("focus") {
                palette.focus = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("codeKey") {
                palette.code_key = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("codeString") {
                palette.code_string = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("codeNumber") {
                palette.code_number = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("codeLiteral") {
                palette.code_literal = ThemeColor::parse(value)?;
            }
        }
        Ok(palette)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ThemeSource {
    Palette(Palette),
    File(Setting<String>),
}
impl ThemeSource {
    pub fn from_options(options: &Options) -> Result<Self, Error> {
        if let Some(file) = options.optional("file") {
            options.only(&["file"])?;
            let path = file.string()?;
            if path.value.is_empty() {
                return Err(file.error("Theme file path must not be empty"));
            }
            Ok(Self::File(path))
        } else {
            Palette::from_options(options).map(Self::Palette)
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThemeSettings {
    pub name: Setting<String>,
    pub definitions: Options,
    pub source: ThemeSource,
}
impl ThemeSettings {
    pub fn from_options(options: &Options) -> Result<Self, Error> {
        let name = match options.optional("theme") {
            Some(value) => value.string()?,
            None => Setting::default("terminal".into()),
        };
        let definitions = options.optional("themes").cloned().unwrap_or_default();
        let mut selected =
            BuiltinTheme::named(&name.value).map(|theme| ThemeSource::Palette(theme.palette()));
        for (key, definition) in definitions.fields()? {
            if key.trim().is_empty() || key.trim() != key || key.chars().any(char::is_control) {
                return Err(definition.error("Theme name must be nonempty without surrounding whitespace or control characters"));
            }
            if BuiltinTheme::named(key).is_some() {
                return Err(definition.error(format!(
                    "Cannot replace built-in theme {key:?}; choose a custom name"
                )));
            }
            let source = ThemeSource::from_options(definition)?;
            if key == &name.value {
                selected = Some(source);
            }
        }
        let source = selected
            .ok_or_else(|| Error::new(&name.source, format!("Unknown theme {:?}", name.value)))?;
        Ok(Self {
            name,
            definitions,
            source,
        })
    }
}
