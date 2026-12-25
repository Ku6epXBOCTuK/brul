use crate::{BorderSegment, Color, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub(super) struct BorderEdge {
    pub horizontal: bool,
    pub line: i32,
    pub start: i32,
    pub end: i32,
    pub width: u32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug)]
struct Span {
    start: i32,
    end: i32,
    width: u32,
    color: Color,
}

#[derive(Clone, Debug)]
struct Line {
    line: i32,
    spans: Vec<Span>,
}

fn claim(edges: &[BorderEdge], horizontal: bool) -> Vec<Line> {
    let mut groups: HashMap<i32, (usize, Vec<BorderEdge>)> = HashMap::new();
    for &edge in edges.iter().filter(|edge| edge.horizontal == horizontal) {
        if edge.end <= edge.start || edge.width == 0 || edge.color.a == 0 {
            continue;
        }
        let order = groups.len();
        groups
            .entry(edge.line)
            .or_insert((order, Vec::new()))
            .1
            .push(edge);
    }

    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_unstable_by_key(|(_, (order, _))| *order);
    let mut lines = Vec::new();
    for (line, (_, group)) in groups {
        let mut points = Vec::new();
        for edge in &group {
            points.push(edge.start);
            points.push(edge.end);
        }
        points.sort_unstable();
        points.dedup();
        let mut spans: Vec<Span> = Vec::new();
        for pair in points.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let winner = group
                .iter()
                .filter(|edge| edge.start <= start && edge.end >= end)
                .max_by_key(|edge| edge.width);
            let Some(winner) = winner else {
                continue;
            };
            let span = Span {
                start,
                end,
                width: winner.width,
                color: winner.color,
            };
            if let Some(last) = spans.last_mut()
                && last.end == start
                && last.width == span.width
                && last.color == span.color
            {
                last.end = end;
                continue;
            }
            spans.push(span);
        }
        if !spans.is_empty() {
            lines.push(Line { line, spans });
        }
    }
    lines
}

fn band_start(line: i32, width: u32) -> i32 {
    line - (width / 2) as i32
}

fn overlaps(left_start: i32, left_end: i32, right_start: i32, right_end: i32) -> bool {
    left_start < right_end && right_start < left_end
}

fn crosses(h_span: &Span, h_line: i32, v_line: i32, v_span: &Span) -> bool {
    let h_band = (
        band_start(h_line, h_span.width),
        band_start(h_line, h_span.width) + h_span.width as i32,
    );
    let v_band = (
        band_start(v_line, v_span.width),
        band_start(v_line, v_span.width) + v_span.width as i32,
    );
    overlaps(h_span.start, h_span.end, v_band.0, v_band.1)
        && overlaps(v_span.start, v_span.end, h_band.0, h_band.1)
}

pub(super) fn resolve(edges: &[BorderEdge]) -> Vec<BorderSegment> {
    let mut h = claim(edges, true);
    let v = claim(edges, false);
    extend_horizontals(&mut h, &v);

    let mut segments = Vec::new();
    for line in &h {
        for span in &line.spans {
            if span.end > span.start {
                segments.push(horizontal_segment(line.line, span));
            }
        }
    }
    for v_line in &v {
        for span in &v_line.spans {
            if h.is_empty() {
                segments.push(vertical_segment(v_line.line, span));
            } else {
                trim_vertical(v_line.line, span, &h, &mut segments);
            }
        }
    }
    segments
}

fn extend_horizontals(h: &mut [Line], v: &[Line]) {
    for line in h {
        let mut vertical_at: Vec<(i32, i32)> = Vec::new();
        for span in &line.spans {
            for v_line in v {
                for v_span in &v_line.spans {
                    if crosses(span, line.line, v_line.line, v_span) {
                        vertical_at.push((v_line.line, v_span.width as i32));
                    }
                }
            }
        }
        vertical_at.sort_unstable();
        vertical_at.dedup();
        for (x, width) in vertical_at {
            let half = width / 2;
            let left = line.spans.iter().rposition(|span| span.end <= x + half);
            let right = line.spans.iter().position(|span| span.start >= x - half);
            match (left, right) {
                (Some(left), _) => {
                    line.spans[left].end = line.spans[left].end.max(x + half);
                    if let Some(right) = right {
                        line.spans[right].start = line.spans[right].start.max(line.spans[left].end);
                        if line.spans[right].end <= line.spans[right].start {
                            line.spans.remove(right);
                        }
                    }
                }
                (None, Some(right)) => {
                    line.spans[right].start = line.spans[right].start.min(x - half);
                }
                (None, None) => {
                    if let Some(span) = line
                        .spans
                        .iter_mut()
                        .find(|span| span.start <= x && x < span.end)
                    {
                        span.start = span.start.min(x - half);
                        span.end = span.end.max(x + half);
                    }
                }
            }
        }
    }
}

fn trim_vertical(line: i32, span: &Span, h: &[Line], out: &mut Vec<BorderSegment>) {
    let v_band = (
        band_start(line, span.width),
        band_start(line, span.width) + span.width as i32,
    );
    let mut cuts = Vec::new();
    for h_line in h {
        for h_span in &h_line.spans {
            if !overlaps(h_span.start, h_span.end, v_band.0, v_band.1) {
                continue;
            }
            let h_band = (
                band_start(h_line.line, h_span.width),
                band_start(h_line.line, h_span.width) + h_span.width as i32,
            );
            if h_band.1 > span.start && h_band.0 < span.end {
                cuts.push((h_band.0.max(span.start), h_band.1.min(span.end)));
            }
        }
    }
    cuts.sort_unstable();
    let mut cursor = span.start;
    for (start, end) in cuts {
        if start > cursor {
            out.push(vertical_segment(
                line,
                &Span {
                    start: cursor,
                    end: start,
                    width: span.width,
                    color: span.color,
                },
            ));
        }
        cursor = cursor.max(end);
    }
    if cursor < span.end {
        out.push(vertical_segment(
            line,
            &Span {
                start: cursor,
                end: span.end,
                width: span.width,
                color: span.color,
            },
        ));
    }
}

fn horizontal_segment(line: i32, span: &Span) -> BorderSegment {
    BorderSegment {
        rect: Rect::new(
            span.start,
            band_start(line, span.width),
            (span.end - span.start) as u32,
            span.width,
        ),
        color: span.color,
    }
}

fn vertical_segment(line: i32, span: &Span) -> BorderSegment {
    BorderSegment {
        rect: Rect::new(
            band_start(line, span.width),
            span.start,
            span.width,
            (span.end - span.start) as u32,
        ),
        color: span.color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    const LINE: Color = Color::rgb(200, 200, 200);
    const OTHER: Color = Color::rgb(255, 80, 20);

    fn cell_edges(x: i32, y: i32, w: i32, h: i32, width: u32, color: Color) -> Vec<BorderEdge> {
        vec![
            BorderEdge {
                horizontal: true,
                line: y,
                start: x,
                end: x + w,
                width,
                color,
            },
            BorderEdge {
                horizontal: true,
                line: y + h,
                start: x,
                end: x + w,
                width,
                color,
            },
            BorderEdge {
                horizontal: false,
                line: x,
                start: y,
                end: y + h,
                width,
                color,
            },
            BorderEdge {
                horizontal: false,
                line: x + w,
                start: y,
                end: y + h,
                width,
                color,
            },
        ]
    }

    fn grid() -> Vec<BorderEdge> {
        let mut edges = Vec::new();
        for row in 0..2 {
            for col in 0..2 {
                edges.extend(cell_edges(col * 100, row * 50, 100, 50, 2, LINE));
            }
        }
        edges
    }

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a.x < b.x + b.width as i32
            && b.x < a.x + a.width as i32
            && a.y < b.y + b.height as i32
            && b.y < a.y + a.height as i32
    }

    #[test]
    fn shared_edge_is_emitted_once() {
        let segments = resolve(&grid());
        assert_eq!(segments.iter().filter(|s| s.rect.height == 2).count(), 3);
        assert!(segments.iter().filter(|s| s.rect.width == 2).count() <= 9);
    }

    #[test]
    fn segments_never_overlap() {
        let segments = resolve(&grid());
        for (index, left) in segments.iter().enumerate() {
            for right in segments.iter().skip(index + 1) {
                assert!(
                    !overlap(&left.rect, &right.rect),
                    "overlap: {:?} and {:?}",
                    left.rect,
                    right.rect
                );
            }
        }
    }

    #[test]
    fn horizontal_owns_the_corner() {
        let segments = resolve(&grid());
        let horizontal = segments
            .iter()
            .find(|s| s.rect.height == 2 && s.rect.y == 49)
            .expect("inner horizontal");
        assert_eq!(horizontal.rect.x, -1);
        assert_eq!(horizontal.rect.width, 202);
        let vertical = segments
            .iter()
            .find(|s| s.rect.width == 2 && s.rect.x == 99 && s.rect.y >= 51)
            .expect("inner vertical");
        assert_eq!(vertical.rect.y, 51);
        assert_eq!(vertical.rect.height, 48);
    }

    #[test]
    fn wider_border_wins_a_conflict() {
        let mut edges = grid();
        edges.extend(cell_edges(0, 0, 100, 50, 4, OTHER));
        let segments = resolve(&edges);
        assert!(
            segments
                .iter()
                .any(|s| s.color == OTHER && s.rect.width == 4 && s.rect.x == 98)
        );
    }

    #[test]
    fn transparent_or_zero_borders_emit_nothing() {
        let mut edges = grid();
        for edge in &mut edges {
            edge.color = Color::TRANSPARENT;
        }
        assert!(resolve(&edges).is_empty());
        assert!(resolve(&[]).is_empty());
    }
}
