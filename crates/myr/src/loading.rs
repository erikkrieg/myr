use crate::{
    request::Resource,
    theme::{Role, Theme},
};
use ratatui::{style::Style, text::Line};
use std::time::{Duration, Instant};

/// A stateless activity indicator. Hosts schedule redraws only while work is pending.
pub struct LoadingIndicator {
    started: Instant,
    refreshing: bool,
    elapsed: bool,
}
impl LoadingIndicator {
    pub const INTERVAL: Duration = Duration::from_millis(110);
    pub fn new(started: Instant) -> Self {
        Self {
            started,
            refreshing: false,
            elapsed: true,
        }
    }
    pub fn for_resource<T>(resource: &Resource<T>) -> Option<Self> {
        resource
            .loading_since()
            .map(|started| Self::new(started).refreshing(resource.value().is_some()))
    }
    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }
    pub fn elapsed(mut self, visible: bool) -> Self {
        self.elapsed = visible;
        self
    }
    pub fn line(&self, now: Instant, theme: Theme) -> Line<'static> {
        const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let elapsed = now.saturating_duration_since(self.started);
        let frame = (elapsed.as_millis() / Self::INTERVAL.as_millis()) % FRAMES.len() as u128;
        let mut spans = vec![
            theme.span(FRAMES[frame as usize], Role::Busy),
            theme.span(
                if self.refreshing {
                    " Refreshing"
                } else {
                    " Loading"
                },
                Role::Text,
            ),
        ];
        if self.elapsed {
            spans.push(theme.span(format!(" {}s", elapsed.as_secs()), Role::Muted));
        }
        Line::from(spans).style(Style::reset().patch(theme.base_style()))
    }
}

/// Optional pane-title status: activity while pending, failure until retry, quiet on success.
pub enum LoadStatus {
    Loading(LoadingIndicator),
    Failed,
}
impl LoadStatus {
    pub fn for_resource<T>(resource: &Resource<T>) -> Option<Self> {
        LoadingIndicator::for_resource(resource)
            .map(Self::Loading)
            .or_else(|| resource.error().map(|_| Self::Failed))
    }
    pub fn line(&self, now: Instant, theme: Theme) -> Line<'static> {
        match self {
            Self::Loading(indicator) => indicator.line(now, theme),
            Self::Failed => theme
                .line("! Failed", Role::Negative)
                .style(Style::reset().patch(theme.base_style())),
        }
    }
}
