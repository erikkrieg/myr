use crate::{Error, GridSpec, Located, Source};

/// A fixed terminal-cell count or a positive weight in the remaining space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Track {
    Fixed(u16),
    Flex(u16),
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridSizing {
    pub columns: Option<Located<Vec<Located<Track>>>>,
    pub rows: Option<Located<Vec<Located<Track>>>>,
    pub column_gap: Option<Located<u16>>,
    pub row_gap: Option<Located<u16>>,
}
impl GridSpec {
    pub fn validate_sizing(&self, source: &Source) -> Result<(), Error> {
        if let Some(sizing) = &self.sizing {
            sizing
                .value
                .columns(self.cells.first().map_or(0, Vec::len), source)?;
            sizing.value.rows(self.cells.len(), source)?;
        }
        Ok(())
    }

    pub fn with_columns(mut self, tracks: &[Track]) -> Self {
        self.sizing
            .get_or_insert_with(|| GridSizing::default().into())
            .value
            .columns = Some(
            tracks
                .iter()
                .copied()
                .map(Located::from)
                .collect::<Vec<_>>()
                .into(),
        );
        self
    }
    pub fn with_rows(mut self, tracks: &[Track]) -> Self {
        self.sizing
            .get_or_insert_with(|| GridSizing::default().into())
            .value
            .rows = Some(
            tracks
                .iter()
                .copied()
                .map(Located::from)
                .collect::<Vec<_>>()
                .into(),
        );
        self
    }
    /// Gaps between columns and rows, in terminal cells. Spans include internal gaps.
    pub fn with_gaps(mut self, columns: u16, rows: u16) -> Self {
        let sizing = &mut self
            .sizing
            .get_or_insert_with(|| GridSizing::default().into())
            .value;
        sizing.column_gap = Some(columns.into());
        sizing.row_gap = Some(rows.into());
        self
    }
}
impl GridSizing {
    pub(crate) fn columns(
        &self,
        count: usize,
        source: &Source,
    ) -> Result<(Vec<Track>, u16), Error> {
        axis(&self.columns, &self.column_gap, count, "columns", source)
    }
    pub(crate) fn rows(&self, count: usize, source: &Source) -> Result<(Vec<Track>, u16), Error> {
        axis(&self.rows, &self.row_gap, count, "rows", source)
    }
}
fn axis(
    specified: &Option<Located<Vec<Located<Track>>>>,
    gap: &Option<Located<u16>>,
    count: usize,
    name: &str,
    source: &Source,
) -> Result<(Vec<Track>, u16), Error> {
    let tracks = if let Some(tracks) = specified {
        if tracks.value.len() != count {
            return Err(Error::new(
                &tracks.source,
                format!("Expected {count} {name} tracks"),
            ));
        }
        for track in &tracks.value {
            if matches!(track.value, Track::Fixed(0) | Track::Flex(0)) {
                return Err(Error::new(
                    &track.source,
                    "Track sizes and weights must be positive",
                ));
            }
        }
        tracks.value.iter().map(|t| t.value).collect::<Vec<_>>()
    } else {
        vec![Track::Flex(1); count]
    };
    let spacing = gap.as_ref().map_or(0, |g| g.value);
    let fixed: u64 = tracks
        .iter()
        .map(|t| match t {
            Track::Fixed(n) => u64::from(*n),
            _ => 0,
        })
        .sum();
    let minimum = fixed + u64::from(spacing) * count.saturating_sub(1) as u64;
    if minimum > u64::from(u16::MAX) {
        return Err(Error::new(
            gap.as_ref()
                .map(|g| &g.source)
                .or_else(|| specified.as_ref().map(|t| &t.source))
                .unwrap_or(source),
            format!("Fixed {name} tracks and gaps exceed the terminal size limit"),
        ));
    }
    Ok((tracks, spacing))
}
