use super::{
    geometry::{Geometry, Knot, Port},
    *,
};
use crate::theme::{Gradient, Theme};
use ratatui::{
    style::{Color, Modifier, Style},
    widgets::Paragraph,
};
use std::ops::{Range, RangeInclusive};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn fit(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.into();
    }
    if width == 0 {
        return String::new();
    }
    let mut result = String::new();
    let mut used = 0;
    for glyph in text.graphemes(true) {
        if used + glyph.width() >= width {
            break;
        }
        result.push_str(glyph);
        used += glyph.width();
    }
    result.push('…');
    result
}

const SUBROWS: usize = 2;
const BLANK: usize = usize::MAX;
const ACCENTS: [Role; 4] = [Role::Accent3, Role::Accent2, Role::Accent4, Role::Accent];
const RIBBON_CANVAS_MIX: f64 = 0.20;

fn draw_pool_caption(
    frame: &mut Frame,
    raster: &Raster,
    inks: &Inks,
    graph: &Geometry,
    (x, step): (i32, i32),
    (label, value): &(String, String),
    theme: Theme,
) {
    let hub = inks.ribbons.len();
    let pool = graph.stations[hub].port;
    let area = raster.area;
    let row = (pool.middle() - raster.offset).floor() as i32;
    if !(0..i32::from(area.width)).contains(&x) || !(0..i32::from(area.height)).contains(&row) {
        return;
    }
    let available = x.min(step - 1).saturating_sub(1).max(0) as usize;
    let lines = [fit(label, available), fit(value, available)];
    let height = usize::from(area.height).min(lines.len());
    let stride = usize::from(area.width);
    let right = x.saturating_sub(1).max(0) as usize;
    let spans = lines.each_ref().map(|text| right - text.width()..right);
    let spans = &spans[..height];
    let pool_start = (pool.top - raster.offset).floor() as i32;
    let pool_end = (pool.top + pool.height - raster.offset).ceil() as i32;
    let last = i32::from(area.height) - height as i32;
    let preferred = row.min(last);
    let first = pool_start.clamp(0, preferred);
    let end = (pool_end - height as i32).clamp(preferred, last);
    let row = raster
        .fitted_row(first..=end, preferred, spans, |id| {
            id < hub && graph.stations[id].parent == Some(hub)
        })
        .unwrap_or_else(|| {
            let mut coverage = vec![0usize; hub + 1];
            (first.max(preferred - 3)..=end.min(preferred + 3))
                .max_by_key(|&candidate| {
                    coverage.fill(0);
                    for (i, span) in spans.iter().enumerate() {
                        let y = (candidate as usize + i) * SUBROWS;
                        for subrow in y..y + SUBROWS {
                            let start = subrow * stride;
                            for &id in &raster.samples[start + span.start..start + span.end] {
                                coverage[id.min(hub)] += 1;
                            }
                        }
                    }
                    (
                        coverage.iter().copied().max().unwrap(),
                        std::cmp::Reverse(candidate.abs_diff(preferred)),
                    )
                })
                .unwrap()
        });
    for (i, text) in lines.into_iter().enumerate() {
        let y = area.y + row as u16;
        if i as u16 >= area.bottom() - y {
            break;
        }
        let width = text.width() as u16;
        if width == 0 {
            continue;
        }
        let pos = Position::new(area.x + x as u16 - width - 1, y + i as u16);
        raster.caption(frame, inks, pos, &text, theme.base_style());
    }
}

#[derive(Clone, Copy)]
struct RibbonColor {
    gradient: Gradient,
    first_x: i32,
    columns: usize,
}
impl RibbonColor {
    fn at(self, x: usize) -> Color {
        let index = (x as i32 - self.first_x).max(0) as usize;
        self.gradient.step(index, self.columns)
    }
}

struct Inks<'a> {
    ribbons: &'a [RibbonColor],
    nodes: &'a [Color],
    background: Color,
}
impl Inks<'_> {
    fn at(&self, sample: usize, x: usize) -> Color {
        if sample < self.ribbons.len() {
            self.ribbons[sample].at(x)
        } else {
            self.nodes[sample - self.ribbons.len()]
        }
    }
}

struct Raster {
    area: Rect,
    offset: f64,
    samples: Vec<usize>,
}
impl Raster {
    fn new(area: Rect, offset: usize) -> Self {
        Self {
            area,
            offset: offset as f64,
            samples: vec![BLANK; usize::from(area.width) * usize::from(area.height) * SUBROWS],
        }
    }
    fn cell_samples(&self, x: usize, y: usize) -> (usize, usize) {
        let stride = usize::from(self.area.width);
        let first = y * SUBROWS * stride + x;
        (self.samples[first], self.samples[first + stride])
    }

    fn fitted_row(
        &self,
        rows: RangeInclusive<i32>,
        anchor: i32,
        spans: &[Range<usize>],
        connected: impl Fn(usize) -> bool,
    ) -> Option<i32> {
        let first = spans.iter().position(|span| !span.is_empty())?;
        rows.filter(|&row| {
            let id = self
                .cell_samples(spans[first].start, row as usize + first)
                .0;
            id != BLANK
                && connected(id)
                && spans.iter().enumerate().all(|(line, span)| {
                    span.clone()
                        .all(|x| self.cell_samples(x, row as usize + line) == (id, id))
                })
        })
        .min_by_key(|&row| row.abs_diff(anchor))
    }

    fn caption(&self, frame: &mut Frame, inks: &Inks, pos: Position, text: &str, style: Style) {
        let y = usize::from(pos.y - self.area.y);
        let buffer = frame.buffer_mut();
        let mut column = pos.x;
        for glyph in text.graphemes(true) {
            let width = glyph.width();
            if width == 0 || glyph.chars().any(char::is_control) {
                continue;
            }
            let x = usize::from(column - self.area.x);
            // Letter backgrounds fill the whole cell, including both columns of a wide glyph.
            let covered = (x..x + width).all(|x| {
                let (top, bottom) = self.cell_samples(x, y);
                top != BLANK && bottom != BLANK
            });
            let backing = if covered {
                let ink = inks.at(self.cell_samples(x, y).1, x);
                if ink != Color::Reset && Some(ink) != style.fg {
                    style.bg(ink)
                } else {
                    style
                }
            } else {
                style
            };
            buffer[(column, pos.y)].reset();
            buffer.set_string(column, pos.y, glyph, backing);
            column += width as u16;
        }
    }

    fn slice(&mut self, x: i32, port: Port, id: usize) {
        if x < 0 || x >= i32::from(self.area.width) || port.height <= 0. {
            return;
        }
        let y = (port.top - self.offset) * SUBROWS as f64;
        let first = y.round() as i64;
        let end = ((y + port.height * SUBROWS as f64).round() as i64).max(first + 1);
        for subrow in first.max(0)..end.min(i64::from(self.area.height) * SUBROWS as i64) {
            self.samples[subrow as usize * usize::from(self.area.width) + x as usize] = id;
        }
    }
    fn ribbon(&mut self, id: usize, start: (i32, Knot), end: (i32, Knot)) {
        let ((x0, a), (x1, b)) = if start.0 < end.0 {
            (start, end)
        } else {
            (end, start)
        };
        if a.port.height <= 0. || b.port.height <= 0. {
            return;
        }
        // Adjacent columns share a sampled boundary. At the two ports keep the
        // first and last columns identical to their bar, including hairline links.
        let columns = x1 - x0 - 1;
        let edge = |boundary: i32| {
            let t = if boundary == 0 || (boundary == 1 && a.handle == 0.) {
                0.0
            } else if boundary == columns || (boundary == columns - 1 && b.handle == 0.) {
                1.0
            } else {
                (f64::from(boundary) - 0.5) / f64::from(columns - 1)
            };
            let eased = t * t * (3. - 2. * t);
            let bend = 3. * t * (1. - t) * ((1. - t) * a.handle - t * b.handle);
            let top = a.port.top + (b.port.top - a.port.top) * eased + bend;
            let height = a.port.height + (b.port.height - a.port.height) * eased;
            (top, top + height.max(1. / SUBROWS as f64))
        };
        for x in (x0 + 1).max(0)..x1.min(i32::from(self.area.width)) {
            let k = x - x0 - 1;
            let (left_top, left_bottom) = edge(k);
            let (right_top, right_bottom) = edge(k + 1);
            let top = left_top.min(right_top);
            self.slice(
                x,
                Port {
                    top,
                    height: left_bottom.max(right_bottom) - top,
                },
                id,
            );
        }
    }
    fn interior_label(
        &self,
        anchor: Rect,
        peers: &[i32],
        widths: [usize; 2],
        connected: impl Fn(usize) -> bool,
    ) -> Rect {
        let row = i32::from(anchor.y - self.area.y);
        let i = peers.partition_point(|&y| y < row);
        let first = if i == 0 {
            0
        } else {
            (peers[i - 1] + row + 2) / 2
        };
        let limit = peers
            .get(i + 1)
            .map_or(i32::from(self.area.height), |next| (next + row + 2) / 2);
        let left = usize::from(anchor.x - self.area.x);
        let stride = usize::from(self.area.width);
        let first = first.max(0);
        let last = limit.min(i32::from(self.area.height)) - i32::from(anchor.height);
        let spans = widths.map(|width| left..left + width);
        let top = self
            .fitted_row(
                first..=last,
                row,
                &spans[..usize::from(anchor.height)],
                connected,
            )
            .or_else(|| {
                (first.max(row - 4)..=last.min(row + 4)).min_by_key(|&y| {
                    let mut painted = 0;
                    for subrow in
                        y as usize * SUBROWS..(y as usize + usize::from(anchor.height)) * SUBROWS
                    {
                        let start = subrow * stride + left;
                        painted += self.samples[start..start + usize::from(anchor.width)]
                            .iter()
                            .filter(|&&id| id != BLANK)
                            .count();
                    }
                    (painted, (y - row).abs())
                })
            })
            .unwrap_or(row);
        Rect::new(
            anchor.x,
            self.area.y + top as u16,
            anchor.width,
            anchor.height,
        )
    }
    fn paint<Id: Clone>(
        &self,
        frame: &mut Frame,
        inks: &Inks,
        ids: &[Visible<'_, Id>],
        picks: &mut RibbonHits<Id>,
    ) {
        picks.area = self.area;
        picks.ids = ids.iter().map(|v| v.node.id.clone()).collect();
        picks.cells.resize(
            usize::from(self.area.width) * usize::from(self.area.height),
            BLANK,
        );
        let width = usize::from(self.area.width);
        for (index, pick) in picks.cells.iter_mut().enumerate() {
            let x = index % width;
            let y = index / width;
            let (top, bottom) = self.cell_samples(x, y);
            let primary = if bottom != BLANK { bottom } else { top };
            if primary == BLANK {
                continue;
            }
            *pick = if primary >= inks.ribbons.len() {
                primary - inks.ribbons.len()
            } else {
                primary
            };
            // Each half block shows one ribbon's color at this column. Coverage
            // changes its silhouette; only travel along a link changes its hue.
            let color = inks.at(primary, x);
            let (glyph, fg, background, reverse) = match (top, bottom) {
                (BLANK, _) => ('▄', color, inks.background, false),
                (_, BLANK) => ('▄', color, inks.background, true),
                _ if top == bottom => ('█', color, color, false),
                _ => {
                    let upper = inks.at(top, x);
                    let glyph = if upper == color { '█' } else { '▄' };
                    (glyph, color, upper, false)
                }
            };
            let cell = &mut frame.buffer_mut()[(self.area.x + x as u16, self.area.y + y as u16)];
            cell.set_char(glyph).set_fg(fg).set_bg(background);
            cell.modifier.set(Modifier::REVERSED, reverse);
        }
    }
}

impl<Id: Clone + Ord> Flow<Id> {
    pub(super) fn draw(&mut self, frame: &mut Frame, view: View) {
        self.hits.clear();
        self.ribbons.clear();
        let area = view.area;
        if self.area != area {
            self.follow = true;
        }
        self.area = area;
        if area.is_empty() {
            self.scroll.update(0, 0);
            return;
        }
        let theme = view.theme;
        let heading = theme.line(fit(&self.summary.label, area.width.into()), Role::Strong);
        frame.render_widget(
            Paragraph::new(heading),
            Rect::new(area.x, area.y, area.width, 1),
        );
        let mut top = 1;
        // Keep each formatted metric intact when it wraps to a second line.
        let mut line = String::new();
        for metric in &self.summary.lines {
            if !line.is_empty()
                && line.width() + metric.width() + 3 > usize::from(area.width)
                && top + 2 < area.height
            {
                frame.render_widget(
                    Paragraph::new(theme.line(std::mem::take(&mut line), Role::Text)),
                    Rect::new(area.x, area.y + top, area.width, 1),
                );
                top += 1;
            }
            if !line.is_empty() {
                line.push_str(" · ");
            }
            line.push_str(metric);
        }
        if !line.is_empty() && top < area.height {
            frame.render_widget(
                Paragraph::new(theme.line(fit(&line, area.width.into()), Role::Text)),
                Rect::new(area.x, area.y + top, area.width, 1),
            );
            top += 1;
        }
        let body = Rect::new(area.x, area.y + top, area.width, area.height - top);
        if body.is_empty() {
            self.scroll.update(0, 0);
            return;
        }
        let nodes = visible(&self.incoming, &self.outgoing, &self.expanded);
        if nodes.is_empty() {
            self.scroll.update(0, body.height.into());
            frame.render_widget(Paragraph::new(theme.line("No flows", Role::Muted)), body);
            return;
        }
        let graph = Geometry::new(&nodes, body.height.into(), self.edge_leaves);
        self.scroll.update(graph.height, body.height.into());
        let selected = nodes
            .iter()
            .position(|v| Some(&v.node.id) == self.selected.as_ref());
        let focused_node = selected.filter(|_| view.focused);
        if self.follow
            && let Some(i) = selected
        {
            self.scroll
                .follow(graph.stations[i].port.middle().floor() as usize + 1);
        }
        self.follow = false;
        let offset = self.scroll.offset();
        let rect = self.scroll.metrics().content_area(body);
        if rect.width == 0 {
            return;
        }
        let stages = graph.right - graph.left;
        let margin = ((i32::from(rect.width) - 1 - 16 * stages) / 2).clamp(12, 20);
        let step = ((i32::from(rect.width) - margin * 2 - 1) / stages).max(16);
        let graph_width = margin * 2 + step * stages + 1;
        let selected_stage = selected.map_or(0, |i| graph.stations[i].stage);
        let pan = (margin + (selected_stage - graph.left) * step - i32::from(rect.width) / 2)
            .clamp(0, (graph_width - i32::from(rect.width)).max(0));
        let station_x = |stage| margin + (stage - graph.left) * step - pan;
        let hub = nodes.len();
        let mut pixels = Raster::new(rect, offset);
        let pool_color = self
            .summary
            .color
            .unwrap_or_else(|| theme.style(Role::Accent2).fg.unwrap_or(Color::Reset));
        let mut node_colors = Vec::with_capacity(hub + 1);
        for (item, s) in nodes.iter().zip(&graph.stations) {
            let color = item
                .node
                .color
                .or_else(|| node_colors.get(s.parent.unwrap()).copied())
                .unwrap_or_else(|| {
                    theme
                        .style(ACCENTS[s.color % ACCENTS.len()])
                        .fg
                        .unwrap_or(Color::Reset)
                });
            node_colors.push(if theme.color { color } else { Color::Reset });
        }
        node_colors.push(if theme.color {
            pool_color
        } else {
            Color::Reset
        });
        let background = theme.base_style().bg.unwrap_or(Color::Reset);
        let canvas = match background {
            Color::Rgb(..) => background,
            // The terminal owns the actual RGB value of default and ANSI backgrounds.
            _ => Color::Rgb(22, 22, 26),
        };
        let mut ribbons = Vec::with_capacity(hub);
        for (i, s) in graph.stations[..hub].iter().enumerate() {
            let parent = s.parent.unwrap();
            let node_x = station_x(s.stage);
            let parent_x = station_x(graph.stations[parent].stage);
            if s.link_port.height > 0. && s.attachment.height > 0. {
                let mut from = (node_x, s.link_port.into());
                for &(stage, knot) in &s.via {
                    let waypoint = (station_x(stage), knot);
                    pixels.ribbon(i, from, waypoint);
                    pixels.slice(waypoint.0, knot.port, i);
                    from = waypoint;
                }
                pixels.ribbon(i, from, (parent_x, s.attachment.into()));
            }
            let (left, right) = if node_x < parent_x {
                (i, parent)
            } else {
                (parent, i)
            };
            let ribbon_endpoint = |color| {
                if Some(i) == focused_node {
                    color
                } else {
                    Gradient::new(color, canvas).at(RIBBON_CANVAS_MIX)
                }
            };
            ribbons.push(RibbonColor {
                gradient: Gradient::new(
                    ribbon_endpoint(node_colors[left]),
                    ribbon_endpoint(node_colors[right]),
                ),
                first_x: node_x.min(parent_x) + 1,
                columns: (node_x.abs_diff(parent_x) - 1) as usize,
            });
        }
        for (i, s) in graph.stations.iter().enumerate() {
            let mut port = s.port;
            if port.height == 0. {
                if i == hub {
                    continue;
                }
                port.height = 1. / SUBROWS as f64;
            }
            pixels.slice(station_x(s.stage), port, hub + i);
        }
        let inks = Inks {
            ribbons: &ribbons,
            nodes: &node_colors,
            background,
        };
        pixels.paint(frame, &inks, &nodes, &mut self.ribbons);
        let pool = graph.stations[hub].port;
        if pool.height > 0.
            && let Some(caption) = &self.summary.pool_caption
        {
            draw_pool_caption(
                frame,
                &pixels,
                &inks,
                &graph,
                (station_x(0), step),
                caption,
                theme,
            );
        }
        let mut label_rows = std::collections::BTreeMap::<i32, Vec<i32>>::new();
        for station in &graph.stations[..hub] {
            label_rows
                .entry(station.stage)
                .or_default()
                .push(station.port.middle().floor() as i32 - offset as i32);
        }
        for rows in label_rows.values_mut() {
            rows.sort_unstable();
        }
        for (i, s) in graph.stations[..hub].iter().enumerate() {
            let x = station_x(s.stage);
            let mid = s.port.middle().floor() as i32 - offset as i32;
            if !(0..i32::from(rect.height)).contains(&mid) {
                continue;
            }
            let node = nodes[i].node;
            let expanded = self.expanded.contains(&node.id);
            let glyph = if node.children.is_empty() {
                ""
            } else if expanded {
                "▾ "
            } else {
                "▸ "
            };
            let max_width = if s.stage == graph.left || s.stage == graph.right {
                margin
            } else {
                step - 2
            };
            let available = if nodes[i].branch == Branch::Incoming {
                x.min(i32::from(rect.width))
            } else {
                i32::from(rect.width) - x - 1
            };
            let limit = (max_width.min(available) - 1).max(0) as usize;
            let title = fit(&format!("{glyph}{}", node.label), limit);
            let value = fit(&node.value, limit);
            let width = title.width().max(value.width());
            if width == 0 || x < 0 || x >= i32::from(rect.width) {
                continue;
            }
            let lx = if nodes[i].branch == Branch::Incoming {
                x - width as i32 - 1
            } else {
                x + 1
            };
            let caption_height = rect.height.min(2);
            let text = Rect::new(
                rect.x + lx as u16,
                rect.y + (mid as u16).min(rect.height - caption_height),
                width as u16,
                caption_height,
            );
            let text = if s.stage != graph.left && s.stage != graph.right {
                pixels.interior_label(
                    text,
                    &label_rows[&s.stage],
                    [title.width(), value.width()],
                    |id| id < hub && (id == i || graph.stations[id].parent == Some(i)),
                )
            } else {
                text
            };
            let selected = Some(i) == focused_node;
            for (line, (string, role)) in [(&title, Role::Text), (&value, node.value_role)]
                .into_iter()
                .enumerate()
                .take(text.height.into())
            {
                let style = if selected {
                    theme
                        .cursor()
                        .patch(theme.style(role))
                        .add_modifier(Modifier::BOLD)
                } else {
                    theme.base_style().patch(theme.style(role))
                };
                pixels.caption(
                    frame,
                    &inks,
                    Position::new(text.x, text.y + line as u16),
                    string,
                    style,
                );
            }
            self.hits.push(Hit {
                id: node.id.clone(),
                row: text,
                disclosure: if glyph.is_empty() {
                    Rect::default()
                } else {
                    Rect::new(text.x, text.y, text.width.min(2), 1)
                },
                text,
            });
        }
        self.scroll.metrics().render(frame, body, theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn two_lines_move_together_only_onto_an_attached_ribbon() {
        let mut raster = Raster::new(Rect::new(0, 0, 12, 9), 0);
        let anchor = Rect::new(1, 4, 5, 2);
        for x in 1..6 {
            raster.slice(
                x,
                Port {
                    top: 2.,
                    height: if x < 3 { 2. } else { 1. },
                },
                0,
            );
            raster.slice(
                x,
                Port {
                    top: 1.,
                    height: 0.5,
                },
                1,
            );
        }
        let place = |id| raster.interior_label(anchor, &[4], [5, 2], |sample| sample == id);
        assert_eq!(place(0), Rect::new(1, 2, 5, 2));
        assert_eq!(place(1), anchor);
    }

    #[test]
    fn a_partial_cell_uses_canvas_for_the_whole_grapheme() {
        let area = Rect::new(0, 0, 5, 1);
        let mut raster = Raster::new(area, 0);
        for (x, top, height) in [(0, 0., 1.), (1, 0., 0.5), (2, 0.5, 0.5), (3, 0., 1.)] {
            raster.slice(x, Port { top, height }, 0);
        }
        let style = Style::default().fg(Color::Yellow).bg(Color::DarkGray);
        let inks = Inks {
            ribbons: &[],
            nodes: &[Color::Green],
            background: Color::DarkGray,
        };
        let mut terminal = Terminal::new(TestBackend::new(5, 1)).unwrap();
        terminal
            .draw(|frame| raster.caption(frame, &inks, Position::new(0, 0), "~65水", style))
            .unwrap();
        let buffer = terminal.backend().buffer();
        for (x, glyph, bg) in [
            (0, "~", Color::Green),
            (1, "6", Color::DarkGray),
            (2, "5", Color::DarkGray),
            (3, "水", Color::DarkGray),
        ] {
            assert_eq!(buffer[(x, 0)].symbol(), glyph);
            assert_eq!((buffer[(x, 0)].fg, buffer[(x, 0)].bg), (Color::Yellow, bg));
        }
    }
}
