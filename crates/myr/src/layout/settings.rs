use super::{Error, Located, Options, ResolvedWidgetSettings, Source};
use crate::{pane::Placement, ratatui::layout::Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Framework,
    ApplicationPane,
    ApplicationScreen,
    UserPane,
    UserScreen,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting<T> {
    pub value: T,
    pub layer: Layer,
    pub source: Source,
}
impl<T> Setting<T> {
    pub(crate) fn default(value: T) -> Self {
        Self {
            value,
            layer: Layer::Framework,
            source: Source::rust("framework defaults"),
        }
    }
    pub(crate) fn apply(&mut self, patch: &Option<Located<T>>, layer: Layer)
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
#[derive(Clone, Debug, Default)]
pub struct PanePatch {
    pub title: Option<Located<String>>,
    pub border: Option<Located<bool>>,
    pub floating: FloatingPatch,
    pub widget: Options,
}
impl PanePatch {
    pub(crate) fn overlay(&mut self, patch: &Self) {
        if patch.title.is_some() {
            self.title.clone_from(&patch.title);
        }
        if patch.border.is_some() {
            self.border.clone_from(&patch.border);
        }
        self.floating.overlay(&patch.floating);
        self.widget.overlay(&patch.widget, Layer::ApplicationPane);
    }
}
#[derive(Clone, Debug)]
pub struct PaneSettings {
    pub title: Setting<String>,
    pub border: Setting<bool>,
    pub floating: FloatingSettings,
    pub widget: ResolvedWidgetSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatingPosition {
    Center,
    Bottom,
    Fill,
}
#[derive(Clone, Debug, Default)]
pub struct FloatingPatch {
    pub position: Option<Located<FloatingPosition>>,
    pub width: Option<Located<u16>>,
    pub height: Option<Located<u16>>,
}
impl FloatingPatch {
    fn overlay(&mut self, patch: &Self) {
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
#[derive(Clone, Debug)]
pub struct FloatingSettings {
    pub position: Setting<FloatingPosition>,
    pub width: Setting<u16>,
    pub height: Setting<u16>,
}
impl Default for FloatingSettings {
    fn default() -> Self {
        Self {
            position: Setting::default(FloatingPosition::Center),
            width: Setting::default(100),
            height: Setting::default(24),
        }
    }
}
impl FloatingSettings {
    pub(crate) fn apply(&mut self, patch: &FloatingPatch, layer: Layer) -> Result<(), Error> {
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
    pub fn area(&self, screen: Rect) -> Rect {
        match self.position.value {
            FloatingPosition::Center => Placement::Center {
                width: self.width.value,
                height: self.height.value,
            },
            FloatingPosition::Bottom => Placement::Bottom {
                height: self.height.value,
            },
            FloatingPosition::Fill => Placement::Fill,
        }
        .area(screen)
    }
}
