use crate::{Error, Options, Setting};

/// How the interface frames its content. Independent of the color palette,
/// available rows and columns, and terminal graphics support.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InterfaceStyle {
    /// Thin pane borders and inline labels.
    #[default]
    Classic,
    /// Solid title tabs, focus rails and a segmented status bar.
    Ribbon,
    /// Numbered headings and fine rounded frames.
    Folio,
    /// Double frames, column dividers and reversed key labels.
    Commander,
    /// Striped window titles, inset shadows and bracketed shortcuts.
    Desktop,
    /// Borderless surfaces separated by contrasting gutters.
    Tiles,
}

impl InterfaceStyle {
    /// The built-in styles in picker order.
    pub const ALL: [Self; 6] = [
        Self::Classic,
        Self::Ribbon,
        Self::Folio,
        Self::Commander,
        Self::Desktop,
        Self::Tiles,
    ];

    /// Name used in `app.style` and the `:style` command.
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Ribbon => "ribbon",
            Self::Folio => "folio",
            Self::Commander => "commander",
            Self::Desktop => "desktop",
            Self::Tiles => "tiles",
        }
    }

    /// Find a frame style by its configuration name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.name() == name)
    }

    /// Decode a style at its declaration.
    pub fn from_options(node: &Options) -> Result<Setting<Self>, Error> {
        let value = Self::named(&node.string()?.value).ok_or_else(|| {
            node.error(
                "Expected style 'classic', 'ribbon', 'folio', 'commander', 'desktop' or 'tiles'",
            )
        })?;
        Ok(Setting {
            value,
            source: node.source.clone(),
            layer: node.layer,
        })
    }

    /// Describe the presentation in the style picker.
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => "Thin borders and inline labels",
            Self::Ribbon => "Title tabs and a segmented status bar",
            Self::Folio => "Numbered headings and rounded frames",
            Self::Commander => "Double frames and reversed keys",
            Self::Desktop => "Striped windows and shadows",
            Self::Tiles => "Borderless panes with contrasting gutters",
        }
    }
}

/// The background visible outside panes, independent of the palette and frame style.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Background {
    /// Use the interface style's usual background.
    #[default]
    Default,
    /// A continuous gradient across the terminal.
    Gradient,
    /// A user-provided image, with the style's usual background in text mode.
    Image,
}

impl Background {
    /// Background choices. An image needs a user-provided file.
    pub const ALL: [Self; 3] = [Self::Default, Self::Gradient, Self::Image];

    /// Name used by `app.background` and the background picker.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Gradient => "gradient",
            Self::Image => "image",
        }
    }

    /// Find a background by its configuration name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Decode a background at its declaration.
    pub fn from_options(node: &Options) -> Result<Setting<Self>, Error> {
        let value = Self::named(&node.string()?.value)
            .ok_or_else(|| node.error("Expected background 'default', 'gradient' or 'image'"))?;
        Ok(Setting {
            value,
            source: node.source.clone(),
            layer: node.layer,
        })
    }
}
