//! Renderer-independent theme colors and configuration; no filesystem access.
use crate::{Error, Options, Setting, Value};

/// A palette color, independent of any renderer or terminal connection.
///
/// ANSI and indexed colors refer to terminal-owned palette entries; their RGB
/// appearance is not fixed by Myr. Configuration accepts named ANSI colors,
/// `"default"`, an integer from 0 to 255, or `"#RRGGBB"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeColor {
    /// Use the terminal's default foreground or background for the styled channel.
    Reset,
    /// A terminal ANSI slot. Construct with an index in `0..=15`.
    Ansi(u8),
    /// An entry in the terminal's 256-color palette.
    Indexed(u8),
    /// An explicit color with red, green and blue channels in `0..=255`.
    Rgb(u8, u8, u8),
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

impl std::fmt::Display for ThemeColor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Reset => f.write_str("default"),
            Self::Ansi(index) => match ANSI.get(usize::from(index)) {
                Some(name) => f.write_str(name),
                None => write!(f, "{index}"),
            },
            Self::Indexed(index) => write!(f, "{index}"),
            Self::Rgb(r, g, b) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

impl ThemeColor {
    /// Return the explicit RGB channels, if known. The terminal chooses the
    /// appearance of default, ANSI and indexed colors.
    pub const fn rgb(self) -> Option<[u8; 3]> {
        match self {
            Self::Rgb(r, g, b) => Some([r, g, b]),
            Self::Reset | Self::Ansi(_) | Self::Indexed(_) => None,
        }
    }

    /// Use the explicit RGB channels or an application-supplied substitute.
    pub const fn rgb_or(self, fallback: [u8; 3]) -> [u8; 3] {
        match self.rgb() {
            Some(channels) => channels,
            None => fallback,
        }
    }

    /// WCAG relative-luminance contrast for two explicit RGB colors.
    /// Terminal-owned ANSI, indexed and default colors have unknown contrast.
    pub fn contrast_ratio(self, other: Self) -> Option<f64> {
        fn luminance(color: ThemeColor) -> Option<f64> {
            let [r, g, b] = color.rgb()?;
            let linear = |channel: u8| {
                let value = f64::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            Some(0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b))
        }
        let a = luminance(self)?;
        let b = luminance(other)?;
        Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
    }

    /// Parse a configuration color, rejecting unknown names and out-of-range indices.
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

/// Palettes available to every Myr application without custom theme files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinTheme {
    /// Terminal defaults and ANSI colors, with a fixed dark focus background.
    Terminal,
    /// Dark plum surfaces with pink, lavender, teal and amber accents.
    Lavender,
    /// Dark blue-gray surfaces with cyan, blue, violet and peach accents.
    Slate,
    /// Warm light surfaces with purple, blue, teal and rust accents.
    Paper,
    /// Catppuccin Mocha: dark surfaces with mauve, blue, teal and peach accents.
    CatppuccinMocha,
    /// Catppuccin Latte with darker foreground colors for text contrast.
    CatppuccinLatte,
    /// Dracula Classic colors with a darker focus surface for accent contrast.
    Dracula,
}
impl BuiltinTheme {
    /// Every built-in theme in picker order.
    pub const ALL: [Self; 7] = [
        Self::Terminal,
        Self::Lavender,
        Self::Slate,
        Self::Paper,
        Self::CatppuccinMocha,
        Self::CatppuccinLatte,
        Self::Dracula,
    ];
    /// Case-sensitive name used by the configuration's `theme` and `base` settings.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Lavender => "lavender",
            Self::Slate => "slate",
            Self::Paper => "paper",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::CatppuccinLatte => "catppuccin-latte",
            Self::Dracula => "dracula",
        }
    }
    /// Find a built-in theme by its exact configuration name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.name() == name)
    }
    /// The complete palette before user overrides or monochrome rendering.
    pub const fn palette(self) -> Palette {
        use ThemeColor::*;
        match self {
            Self::Terminal => Palette {
                text: Reset,
                background: Reset,
                muted: Reset,
                accent: Ansi(5),
                accent2: Ansi(4),
                accent3: Ansi(6),
                accent4: Ansi(3),
                positive: Ansi(2),
                negative: Ansi(1),
                warning: Ansi(3),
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
                accent2: Rgb(185, 160, 243),
                accent3: Rgb(126, 219, 208),
                accent4: Rgb(239, 198, 141),
                positive: Rgb(124, 221, 164),
                negative: Rgb(255, 130, 146),
                warning: Rgb(242, 205, 134),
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
                accent2: Rgb(138, 175, 241),
                accent3: Rgb(200, 172, 235),
                accent4: Rgb(233, 179, 140),
                positive: Rgb(139, 214, 171),
                negative: Rgb(241, 140, 156),
                warning: Rgb(237, 199, 141),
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
                accent2: Rgb(49, 94, 168),
                accent3: Rgb(20, 107, 101),
                accent4: Rgb(148, 69, 30),
                positive: Rgb(34, 107, 66),
                negative: Rgb(178, 45, 73),
                warning: Rgb(137, 87, 0),
                busy: Rgb(110, 67, 163),
                focus: Rgb(222, 215, 235),
                code_key: Rgb(34, 99, 117),
                code_string: Rgb(53, 99, 47),
                code_number: Rgb(133, 81, 31),
                code_literal: Rgb(128, 76, 159),
            },
            Self::CatppuccinMocha => Palette {
                text: Rgb(205, 214, 244),
                background: Rgb(30, 30, 46),
                muted: Rgb(166, 173, 200),
                accent: Rgb(203, 166, 247),
                accent2: Rgb(137, 180, 250),
                accent3: Rgb(148, 226, 213),
                accent4: Rgb(250, 179, 135),
                positive: Rgb(166, 227, 161),
                negative: Rgb(243, 139, 168),
                warning: Rgb(249, 226, 175),
                busy: Rgb(180, 190, 254),
                focus: Rgb(49, 50, 68),
                code_key: Rgb(137, 180, 250),
                code_string: Rgb(166, 227, 161),
                code_number: Rgb(250, 179, 135),
                code_literal: Rgb(203, 166, 247),
            },
            // Latte's original accents fail text contrast on its light surfaces.
            // Darkened foregrounds preserve hue; base/crust surfaces stay upstream.
            Self::CatppuccinLatte => Palette {
                text: Rgb(76, 79, 105),
                background: Rgb(239, 241, 245),
                muted: Rgb(92, 95, 119),
                accent: Rgb(126, 41, 238),
                accent2: Rgb(10, 84, 232),
                accent3: Rgb(17, 108, 114),
                accent4: Rgb(171, 63, 1),
                positive: Rgb(45, 112, 30),
                negative: Rgb(195, 14, 53),
                warning: Rgb(137, 87, 18),
                busy: Rgb(126, 41, 238),
                focus: Rgb(220, 224, 232),
                code_key: Rgb(10, 84, 232),
                code_string: Rgb(45, 112, 30),
                code_number: Rgb(171, 63, 1),
                code_literal: Rgb(126, 41, 238),
            },
            Self::Dracula => Palette {
                text: Rgb(248, 248, 242),
                background: Rgb(40, 42, 54),
                // Muted adds DIM; using comment blue here would dim labels twice.
                muted: Rgb(248, 248, 242),
                accent: Rgb(189, 147, 249),
                accent2: Rgb(139, 233, 253),
                accent3: Rgb(255, 121, 198),
                accent4: Rgb(255, 184, 108),
                positive: Rgb(80, 250, 123),
                negative: Rgb(255, 85, 85),
                warning: Rgb(241, 250, 140),
                busy: Rgb(139, 233, 253),
                // Upstream's opaque current-line fallback keeps purple/pink readable.
                focus: Rgb(53, 55, 71),
                code_key: Rgb(139, 233, 253),
                code_string: Rgb(241, 250, 140),
                code_number: Rgb(255, 184, 108),
                code_literal: Rgb(189, 147, 249),
            },
        }
    }
}

/// The shared color contract used by every Myr theme and custom widget.
///
/// Colors express UI meaning rather than application-specific widget names.
/// Bold/dim emphasis and cursor behavior are renderer styles, not extra palette
/// fields. The four `code_*` colors are used by Myr's optional `json5` highlighter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Normal foreground for content, input values and readable text on focused items.
    pub text: ThemeColor,
    /// Base surface behind screens, fixed panes and floating panes.
    pub background: ThemeColor,
    /// Supporting labels, metadata and unfocused borders. The renderer also applies dim.
    pub muted: ThemeColor,
    /// Primary general-purpose accent; also used by framework focus chrome and prompts.
    pub accent: ThemeColor,
    /// Second general-purpose accent. Applications choose its meaning.
    pub accent2: ThemeColor,
    /// Third general-purpose accent. Applications choose its meaning.
    pub accent3: ThemeColor,
    /// Fourth general-purpose accent. Applications choose its meaning.
    pub accent4: ThemeColor,
    /// Success states and values with a positive meaning, such as a completed operation.
    pub positive: ThemeColor,
    /// Errors and values with a negative meaning, such as a failed operation.
    pub negative: ThemeColor,
    /// Conditions requiring attention, such as a retry or incomplete result.
    pub warning: ThemeColor,
    /// Loading and saving indicators, independent of pane-focus styling.
    pub busy: ThemeColor,
    /// Background behind the focused row, select option or button; not the pane border.
    pub focus: ThemeColor,
    /// JSON5 property names. Configuration key: `codeKey`.
    pub code_key: ThemeColor,
    /// JSON5 string values. Configuration key: `codeString`.
    pub code_string: ThemeColor,
    /// JSON5 numeric values. Configuration key: `codeNumber`.
    pub code_number: ThemeColor,
    /// JSON5 literals such as `true`, `false` and `null`. Configuration key: `codeLiteral`.
    pub code_literal: ThemeColor,
}
/// A measurable accent/background pair below the recommended contrast target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContrastWarning {
    /// One of the four configuration keys in `Palette::ACCENT_KEYS`.
    pub accent: &'static str,
    /// The `background` or `focus` configuration key.
    pub surface: &'static str,
    /// Relative-luminance ratio, before rounding for display.
    pub ratio: f64,
}
impl Palette {
    /// All configuration keys and their raw colors, in [`Self::KEYS`] order.
    pub const fn entries(self) -> [(&'static str, ThemeColor); 16] {
        // Exhaustive destructuring makes a new palette field require a documentation update.
        let Palette {
            text,
            background,
            muted,
            accent,
            accent2,
            accent3,
            accent4,
            positive,
            negative,
            warning,
            busy,
            focus,
            code_key,
            code_string,
            code_number,
            code_literal,
        } = self;
        [
            ("text", text),
            ("background", background),
            ("muted", muted),
            ("accent", accent),
            ("accent2", accent2),
            ("accent3", accent3),
            ("accent4", accent4),
            ("positive", positive),
            ("negative", negative),
            ("warning", warning),
            ("busy", busy),
            ("focus", focus),
            ("codeKey", code_key),
            ("codeString", code_string),
            ("codeNumber", code_number),
            ("codeLiteral", code_literal),
        ]
    }

    /// General-purpose accent keys in the same order as [`Self::accents`].
    pub const ACCENT_KEYS: [&str; 4] = ["accent", "accent2", "accent3", "accent4"];
    /// Minimum contrast target for accent text on normal and focused surfaces.
    pub const ACCENT_CONTRAST: f64 = 4.5;
    /// Theme-owned colors for application categories, series or other emphasis.
    pub const fn accents(self) -> [ThemeColor; 4] {
        [self.accent, self.accent2, self.accent3, self.accent4]
    }

    /// Advisory only: unknown terminal-owned colors are skipped, never guessed.
    pub fn contrast_warnings(self) -> Vec<ContrastWarning> {
        let mut warnings = Vec::new();
        for (key, accent) in Self::ACCENT_KEYS.into_iter().zip(self.accents()) {
            for (surface, background) in [("background", self.background), ("focus", self.focus)] {
                if let Some(ratio) = accent.contrast_ratio(background)
                    && ratio < Self::ACCENT_CONTRAST
                {
                    warnings.push(ContrastWarning {
                        accent: key,
                        surface,
                        ratio,
                    });
                }
            }
        }
        warnings
    }

    /// Accepted, case-sensitive keys in a theme's `colors` object.
    pub const KEYS: &'static [&'static str] = &[
        "text",
        "background",
        "muted",
        "accent",
        "accent2",
        "accent3",
        "accent4",
        "positive",
        "negative",
        "warning",
        "busy",
        "focus",
        "codeKey",
        "codeString",
        "codeNumber",
        "codeLiteral",
    ];
    /// Start from a built-in `base` (default: `terminal`) and apply partial `colors` overrides.
    /// Unknown keys, custom bases and invalid colors produce configuration errors.
    pub fn from_options(options: &Options) -> Result<Self, Error> {
        options.only(&["base", "colors"])?;
        let base = match options.optional("base") {
            Some(value) => BuiltinTheme::named(&value.string()?.value).ok_or_else(|| {
                value.error(format!(
                    "Theme base must name a built-in theme: {}",
                    BuiltinTheme::ALL.map(BuiltinTheme::name).join(", "),
                ))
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
            if let Some(value) = colors.optional("accent2") {
                palette.accent2 = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("accent3") {
                palette.accent3 = ThemeColor::parse(value)?;
            }
            if let Some(value) = colors.optional("accent4") {
                palette.accent4 = ThemeColor::parse(value)?;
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

/// A complete palette or a reference to a palette file.
#[derive(Clone, Debug, PartialEq)]
pub enum ThemeSource {
    /// Colors resolved from a built-in theme or an inline definition.
    Palette(Palette),
    /// A path and its declaration site, so the loader can resolve relative paths.
    File(Setting<String>),
}
impl ThemeSource {
    /// Parses one entry in `themes` without opening any files.
    ///
    /// If present, `file` must be the only key and its value must be a nonempty
    /// string. Otherwise, `colors` override a built-in `base` that defaults to
    /// `terminal`. Invalid keys, bases, and colors produce errors at their source.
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

/// The selected theme and all custom definitions from the merged app options.
#[derive(Clone, Debug)]
pub struct ThemeSettings {
    /// Case-sensitive selection from `theme`, defaulting to `terminal`.
    pub name: Setting<String>,
    /// All custom definitions, including source locations for individual color overrides.
    pub definitions: Options,
    /// The selected palette or the file reference the caller still needs to load.
    pub source: ThemeSource,
}
impl ThemeSettings {
    /// Selects `theme` from the built-ins and the supplied `themes` object.
    /// Pass merged app options. Within an inline theme's `colors`, user values
    /// take precedence over application defaults for each key.
    ///
    /// Checks every definition, even when unused. Errors identify the location of
    /// an unknown selection, an invalid definition, or an attempt to redefine a
    /// built-in theme. The loader checks file contents separately.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_rgb_overrides_the_callers_pixel_color() {
        use ThemeColor::*;
        let fallback = [45, 91, 255];
        assert_eq!(Rgb(255, 0, 7).rgb(), Some([255, 0, 7]));
        assert_eq!(Rgb(0, 0, 0).rgb_or(fallback), [0; 3]);
        for color in [Reset, Ansi(3), Indexed(196)] {
            assert_eq!(color.rgb(), None);
            assert_eq!(color.rgb_or(fallback), fallback);
        }
    }

    #[test]
    fn rgb_contrast_has_known_reference_values_and_unknown_terminal_colors() {
        use ThemeColor::*;
        assert_eq!(Rgb(0, 0, 0).contrast_ratio(Rgb(255, 255, 255)), Some(21.0));
        assert_eq!(
            Rgb(81, 129, 177).contrast_ratio(Rgb(81, 129, 177)),
            Some(1.0)
        );
        let ratio = Rgb(119, 119, 119)
            .contrast_ratio(Rgb(255, 255, 255))
            .unwrap();
        assert!((ratio - 4.478089).abs() < 0.000001);
        assert!(ratio < Palette::ACCENT_CONTRAST);
        for color in [Reset, Ansi(5), Indexed(255)] {
            assert_eq!(color.contrast_ratio(Rgb(0, 0, 0)), None);
            assert_eq!(Rgb(255, 255, 255).contrast_ratio(color), None);
        }
    }

    #[test]
    fn built_in_rgb_accents_are_distinct_and_readable_on_both_surfaces() {
        for builtin in BuiltinTheme::ALL
            .into_iter()
            .filter(|t| *t != BuiltinTheme::Terminal)
        {
            let palette = builtin.palette();
            let accents = palette.accents();
            for (index, accent) in accents.iter().enumerate() {
                assert!(!accents[..index].contains(accent));
                for surface in [palette.background, palette.focus] {
                    let contrast = accent.contrast_ratio(surface).unwrap();
                    assert!(
                        contrast >= Palette::ACCENT_CONTRAST,
                        "{builtin:?} accent {index}: {contrast}"
                    );
                }
            }
        }
    }
}
