use super::{Error, Located, Options, Source, Value};

/// Identifies where a setting came from.
///
/// User app options override application defaults. For panes, each field takes
/// its last supplied value in the sequence `ApplicationPane`, `ApplicationScreen`,
/// `UserPane`, `UserScreen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Layer {
    /// A fallback supplied by the framework.
    Framework,
    /// An app-wide default declared by the application.
    Application,
    /// A user preference shared by Myr applications.
    Preferences,
    /// An app-wide option supplied by the user.
    User,
    /// An application default shared by all uses of a pane.
    ApplicationPane,
    /// An application setting for one screen or a pane on that screen.
    ApplicationScreen,
    /// A user's pane preference across customizable screens.
    UserPane,
    /// A user's setting for one screen or a pane on that screen.
    UserScreen,
}
/// A typed value and the information needed to trace it back to its declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Setting<T> {
    /// The effective value after applying the supplied layers.
    pub value: T,
    /// The layer that supplied this value.
    pub layer: Layer,
    /// Location to cite in diagnostics, or a label for a value supplied in Rust.
    pub source: Source,
}
impl<T> Setting<T> {
    /// Records `value` as a framework default with the source label `framework defaults`.
    pub fn default(value: T) -> Self {
        Self {
            value,
            layer: Layer::Framework,
            source: Source::rust("framework defaults"),
        }
    }
    /// Clones the supplied value and source and records `layer`. Passing `None`
    /// leaves the setting unchanged. The last supplied value wins regardless of layer.
    pub fn apply(&mut self, patch: &Option<Located<T>>, layer: Layer)
    where
        T: Clone,
    {
        if let Some(patch) = patch {
            *self = Self {
                value: patch.value.clone(),
                source: patch.source.clone(),
                layer,
            };
        }
    }
}
/// Overrides for one pane. Omitted fields inherit their previous values.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PanePatch {
    /// Replacement display title. The final title must be free of control characters.
    pub title: Option<Located<String>>,
    /// Whether to draw a border around the pane.
    pub border: Option<Located<bool>>,
    /// Whether the pane can receive keyboard focus and pointer input.
    pub focusable: Option<Located<bool>>,
    /// Placement overrides used when the pane opens as a float.
    pub floating: FloatingPatch,
    /// Application-defined widget options to merge with inherited values.
    pub widget: Options,
}
impl PanePatch {
    /// Copies supplied pane and floating fields over the current defaults.
    /// An empty widget object leaves the widget untouched. Nonempty objects merge
    /// recursively. Arrays and scalars replace earlier values.
    /// Incoming widget options receive `Layer::ApplicationPane`.
    pub fn overlay(&mut self, patch: &Self) {
        if patch.title.is_some() {
            self.title.clone_from(&patch.title);
        }
        if patch.border.is_some() {
            self.border.clone_from(&patch.border);
        }
        if patch.focusable.is_some() {
            self.focusable.clone_from(&patch.focusable);
        }
        self.floating.overlay(&patch.floating);
        patch.apply_widget(&mut self.widget, Layer::ApplicationPane);
    }

    pub(crate) fn apply_widget(&self, target: &mut Options, layer: Layer) {
        if !matches!(&self.widget.value, Value::Object(fields) if fields.is_empty()) {
            target.overlay(&self.widget, layer);
        }
    }
}
/// The settings a pane uses on a particular screen after resolution.
#[derive(Clone, Debug)]
pub struct PaneSettings {
    /// Display title, defaulting to the registered pane name.
    pub title: Setting<String>,
    /// Whether the pane draws a border. Enabled by default.
    pub border: Setting<bool>,
    /// Whether the pane accepts focus and pointer input. Enabled by default.
    pub focusable: Setting<bool>,
    /// Placement and dimensions to use when this pane floats.
    pub floating: FloatingSettings,
    /// Merged options ready for the application's widget decoder.
    pub widget: Options,
}

/// Effect on the screen behind a floating pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FloatingOverlay {
    /// Leave the surrounding screen unchanged.
    #[default]
    Off,
    /// Fade toward the current theme's surface.
    Dim,
    /// Blend toward an explicit color. The last byte is opacity (0–255).
    Tint([u8; 4]),
}

impl FloatingOverlay {
    /// Opacity of the original dim effect and of six-digit tints.
    pub const DEFAULT_ALPHA: u8 = 153;

    /// Combine the application's enable flag and optional RGBA tint.
    pub fn new(enabled: bool, tint: Option<[u8; 4]>) -> Self {
        match (enabled, tint) {
            (false, _) => Self::Off,
            (true, None) => Self::Dim,
            (true, Some(rgba)) => Self::Tint(rgba),
        }
    }

    /// Decode an app default or a pane override at the original source location.
    pub fn from_options(node: &Options) -> Result<Self, Error> {
        match &node.value {
            Value::Bool(false) => return Ok(Self::Off),
            Value::Bool(true) => return Ok(Self::Dim),
            Value::String(text) => {
                if let Some(hex) = text.strip_prefix('#')
                    && matches!(hex.len(), 6 | 8)
                    && hex.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    let color = u32::from_str_radix(hex, 16).unwrap();
                    let rgba = if hex.len() == 6 {
                        (color << 8) | u32::from(Self::DEFAULT_ALPHA)
                    } else {
                        color
                    };
                    return Ok(Self::Tint(rgba.to_be_bytes()));
                }
            }
            _ => {}
        }
        Err(node.error("Expected true, false, '#RRGGBB' or '#RRGGBBAA' for the floating overlay"))
    }
}

impl From<FloatingOverlay> for Value {
    fn from(overlay: FloatingOverlay) -> Self {
        match overlay {
            FloatingOverlay::Off => Self::Bool(false),
            FloatingOverlay::Dim => Self::Bool(true),
            FloatingOverlay::Tint([r, g, b, FloatingOverlay::DEFAULT_ALPHA]) => {
                Self::String(format!("#{r:02x}{g:02x}{b:02x}"))
            }
            FloatingOverlay::Tint([r, g, b, a]) => {
                Self::String(format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
            }
        }
    }
}

/// How a floating pane occupies the available screen area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FloatingPosition {
    /// Center the pane at the requested size, shrinking it to leave a one-cell margin.
    Center,
    /// Span the full width along the bottom, limiting the height to the available rows.
    Bottom,
    /// Cover the entire area, ignoring the requested width and height.
    Fill,
}
/// Placement overrides for a floating pane. `ScreenPatch::floating` controls membership.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FloatingPatch {
    /// Override the application overlay when this pane floats.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub overlay: Option<Located<FloatingOverlay>>,
    /// How to position the pane within the available area.
    pub position: Option<Located<FloatingPosition>>,
    /// Requested width in terminal columns. Must be positive when supplied.
    pub width: Option<Located<u16>>,
    /// Requested height in terminal rows. Must be positive when supplied.
    pub height: Option<Located<u16>>,
}
impl FloatingPatch {
    fn overlay(&mut self, patch: &Self) {
        if patch.overlay.is_some() {
            self.overlay.clone_from(&patch.overlay);
        }
        if patch.position.is_some() {
            self.position.clone_from(&patch.position);
        }
        if patch.width.is_some() {
            self.width.clone_from(&patch.width);
        }
        if patch.height.is_some() {
            self.height.clone_from(&patch.height);
        }
    }
}
/// Resolved placement and requested outer dimensions of a floating pane.
#[derive(Clone, Debug)]
pub struct FloatingSettings {
    /// Screen effect behind this pane, inherited from the app unless overridden.
    pub overlay: Setting<FloatingOverlay>,
    /// Placement within the available area, defaulting to `FloatingPosition::Center`.
    pub position: Setting<FloatingPosition>,
    /// Width for centered panes, defaulting to 100 terminal columns.
    pub width: Setting<u16>,
    /// Height for centered and bottom panes, defaulting to 24 terminal rows.
    pub height: Setting<u16>,
}
impl Default for FloatingSettings {
    fn default() -> Self {
        Self {
            overlay: Setting::default(FloatingOverlay::Off),
            position: Setting::default(FloatingPosition::Center),
            width: Setting::default(100),
            height: Setting::default(24),
        }
    }
}
impl FloatingSettings {
    /// Applies the supplied fields at `layer`, then checks both dimensions.
    /// If either is zero, the error points to that dimension even when the placement
    /// ignores it. The changes remain in place on error.
    pub fn apply(&mut self, patch: &FloatingPatch, layer: Layer) -> Result<(), Error> {
        self.overlay.apply(&patch.overlay, layer);
        self.position.apply(&patch.position, layer);
        self.width.apply(&patch.width, layer);
        self.height.apply(&patch.height, layer);
        for size in [&self.width, &self.height] {
            if size.value == 0 {
                return Err(Error::new(
                    &size.source,
                    "Floating pane dimensions must be positive",
                ));
            }
        }
        Ok(())
    }
}
