use crate::layout::GraphicsPreference;

/// The user's display choice for a graphical component.
///
/// [`Mode::detect`] gives the standalone runner's default. Configured
/// applications use `ConfigSession::graphics()` to include the app setting,
/// user overrides and temporary display changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Keep the text rendering and omit the toggle from help.
    Unavailable,
    /// Show text and offer graphics.
    Text,
    /// Show graphics and offer text.
    Graphics,
}

impl Mode {
    /// Check the current terminal without reading from the application's input stream.
    ///
    /// Recognizes Rex and Kitty. Set `MYR_KITTY=1` for a different compatible
    /// terminal or `MYR_KITTY=0` to disable detection. Monochrome, dumb terminals
    /// and screen/tmux sessions always use text. Without the `kitty` feature
    /// this returns [`Mode::Unavailable`] regardless of the environment.
    pub fn detect() -> Self {
        #[cfg(feature = "kitty")]
        {
            Self::from_env(|key| {
                std::env::var_os(key).map(|value| value.to_string_lossy().into_owned())
            })
        }
        #[cfg(not(feature = "kitty"))]
        {
            Self::Unavailable
        }
    }

    /// Whether this session can switch between images and text.
    pub fn is_available(self) -> bool {
        self != Self::Unavailable
    }

    /// Whether this view currently uses images.
    pub fn is_enabled(self) -> bool {
        self == Self::Graphics
    }

    #[cfg(feature = "kitty")]
    pub(super) fn from_env(get: impl Fn(&str) -> Option<String>) -> Self {
        let term = get("TERM").unwrap_or_default();
        if ["NO_COLOR", "TMUX", "STY"]
            .iter()
            .any(|key| get(key).is_some())
            || term == "dumb"
            || term.starts_with("screen")
            || term.starts_with("tmux")
        {
            return Self::Unavailable;
        }
        let enabled = match get("MYR_KITTY").as_deref() {
            Some(value) => value == "1",
            None => {
                term == "xterm-kitty"
                    || get("KITTY_WINDOW_ID").is_some()
                    || get("TERM_PROGRAM").is_some_and(|name| {
                        name.eq_ignore_ascii_case("rex") || name.eq_ignore_ascii_case("kitty")
                    })
            }
        };
        if enabled {
            Self::Graphics
        } else {
            Self::Unavailable
        }
    }

    /// Apply the app or user preference without enabling an unavailable backend.
    ///
    /// ```
    /// use myr::{graphics::Mode, layout::GraphicsPreference};
    /// let mode = Mode::detect().with_preference(GraphicsPreference::Kitty);
    /// ```
    #[must_use]
    pub fn with_preference(self, preference: GraphicsPreference) -> Self {
        match (self, preference) {
            (Self::Unavailable, _) => Self::Unavailable,
            (_, GraphicsPreference::Text) => Self::Text,
            (_, GraphicsPreference::Kitty) => Self::Graphics,
        }
    }

    /// Switch views on a compatible terminal. Returns whether the view changed.
    pub fn toggle(&mut self) -> bool {
        *self = match self {
            Self::Unavailable => return false,
            Self::Text => Self::Graphics,
            Self::Graphics => Self::Text,
        };
        true
    }
}
