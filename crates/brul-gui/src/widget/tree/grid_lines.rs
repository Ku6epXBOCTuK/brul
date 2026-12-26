use super::arena::Slot;
use crate::layout::{self, LayoutBox, LayoutStyle};
use crate::widget::snapshot::BorderSegment;
use crate::{Color, Rect};

#[derive(Default)]
pub(super) struct Scratch {
    pub(super) ys: Vec<i32>,
    pub(super) xs: Vec<i32>,
    pub(super) horizontal: Vec<(i32, i32)>,
    pub(super) vertical_runs: Vec<(i32, i32)>,
    pub(super) resolved: Vec<BorderSegment>,
}

pub(super) fn effective_color(color: Color, opacity: f32) -> Color {
    let alpha = (f32::from(color.a) * opacity.clamp(0.0, 1.0)).round() as u8;
    Color {
        a: alpha.min(color.a),
        ..color
    }
}

pub(super) fn resolve(
    container: &LayoutBox,
    boxes: &[LayoutBox],
    cells: &[Slot],
    layout_style: &LayoutStyle,
    width: u32,
    color: Color,
    scratch: &mut Scratch,
) {
    let Scratch {
        ys,
        xs,
        horizontal,
        vertical_runs,
        resolved: out,
    } = scratch;
    out.clear();
    let inner_left =
        container.x + layout_style.border_width.left as i32 + layout_style.padding.left as i32;
    let inner_top =
        container.y + layout_style.border_width.top as i32 + layout_style.padding.top as i32;
    let inner_width = container
        .width
        .saturating_sub(layout::inset_x(layout_style)) as i32;
    let inner_height = container
        .height
        .saturating_sub(layout::inset_y(layout_style)) as i32;
    let band = width as i32;
    let half = band / 2;
    let right = inner_left + inner_width;
    let bottom = inner_top + inner_height;
    if inner_width <= 0 || inner_height <= 0 || band <= 0 || color.a == 0 {
        return;
    }

    ys.clear();
    xs.clear();
    horizontal.clear();
    vertical_runs.clear();
    for &cell in cells {
        let cell = &boxes[cell.index()];
        let y = cell.y + cell.height as i32;
        if y > inner_top && y < bottom {
            ys.push(y);
        }
        let x = cell.x + cell.width as i32;
        if x > inner_left && x < right {
            xs.push(x);
        }
    }
    ys.sort_unstable();
    ys.dedup();
    xs.sort_unstable();
    xs.dedup();

    let mut cursor = inner_top;
    for &boundary in &*ys {
        let start = (boundary - half).max(cursor).max(inner_top);
        let end = (start + band).min(bottom);
        if end > start {
            horizontal.push((start, end));
            cursor = end;
        }
    }

    cursor = inner_top;
    for &(start, end) in &*horizontal {
        if start > cursor {
            vertical_runs.push((cursor, start));
        }
        cursor = cursor.max(end);
    }
    if bottom > cursor {
        vertical_runs.push((cursor, bottom));
    }

    out.reserve(horizontal.len() + xs.len() * vertical_runs.len());
    for &(start, end) in &*horizontal {
        out.push(BorderSegment {
            rect: Rect::new(inner_left, start, inner_width as u32, (end - start) as u32),
            color,
        });
    }
    cursor = inner_left;
    for &boundary in &*xs {
        let start = (boundary - half).max(cursor).max(inner_left);
        let end = (start + band).min(right);
        if end <= start {
            continue;
        }
        cursor = end;
        for &(top, bottom) in &*vertical_runs {
            out.push(BorderSegment {
                rect: Rect::new(start, top, (end - start) as u32, (bottom - top) as u32),
                color,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: Color = Color::rgba(100, 150, 200, 180);

    fn container(x: i32, y: i32, width: u32, height: u32) -> LayoutBox {
        LayoutBox {
            x,
            y,
            width,
            height,
            ..LayoutBox::default()
        }
    }

    fn cell(x: i32, y: i32, width: u32, height: u32) -> LayoutBox {
        container(x, y, width, height)
    }

    fn scenario(root: LayoutBox, cells: &[LayoutBox]) -> (Vec<LayoutBox>, Vec<Slot>) {
        let mut boxes = vec![root];
        boxes.extend_from_slice(cells);
        let cells = (1..boxes.len()).map(|at| Slot::new(at as u32)).collect();
        (boxes, cells)
    }

    fn resolve_for(
        boxes: &[LayoutBox],
        cells: &[Slot],
        style: &LayoutStyle,
        width: u32,
        color: Color,
    ) -> Vec<BorderSegment> {
        let mut scratch = Scratch::default();
        resolve(&boxes[0], boxes, cells, style, width, color, &mut scratch);
        scratch.resolved
    }

    fn assert_disjoint(segments: &[BorderSegment]) {
        for (index, left) in segments.iter().enumerate() {
            for right in segments.iter().skip(index + 1) {
                let overlap_x = left.rect.x < right.rect.x + right.rect.width as i32
                    && right.rect.x < left.rect.x + left.rect.width as i32;
                let overlap_y = left.rect.y < right.rect.y + right.rect.height as i32
                    && right.rect.y < left.rect.y + left.rect.height as i32;
                assert!(
                    !(overlap_x && overlap_y),
                    "overlap: {:?}, {:?}",
                    left,
                    right
                );
            }
        }
    }

    #[test]
    fn two_by_two_grid_draws_one_horizontal_and_one_vertical_line_per_boundary() {
        let cells = [
            cell(10, 10, 30, 10),
            cell(40, 10, 30, 10),
            cell(10, 20, 30, 10),
            cell(40, 20, 30, 10),
        ];
        let (boxes, cells) = scenario(container(10, 10, 60, 20), &cells);
        let segments = resolve_for(&boxes, &cells, &LayoutStyle::default(), 1, LINE);
        assert_disjoint(&segments);
        assert_eq!(segments.len(), 3);
        assert!(segments.iter().all(|s| s.color == LINE));
        assert_eq!(segments[0].rect, Rect::new(10, 20, 60, 1));
        assert_eq!(segments[1].rect, Rect::new(40, 10, 1, 10));
        assert_eq!(segments[2].rect, Rect::new(40, 21, 1, 9));
    }

    #[test]
    fn unequal_columns_and_thick_lines_stay_inside_the_inner_box() {
        let style = LayoutStyle {
            border_width: crate::BorderWidths::all(2),
            ..LayoutStyle::default()
        };
        let root = container(10, 10, 20, 24);
        let cells = [cell(12, 12, 4, 20), cell(16, 12, 12, 20)];
        let (boxes, cells) = scenario(root, &cells);
        let segments = resolve_for(&boxes, &cells, &style, 3, LINE);
        assert_disjoint(&segments);
        assert!(segments.iter().all(|s| s.color == LINE));
        assert!(segments.iter().all(|s| {
            s.rect.x >= 12
                && s.rect.y >= 12
                && s.rect.x + s.rect.width as i32 <= 28
                && s.rect.y + s.rect.height as i32 <= 32
        }));
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].rect.x, 15);
        assert_eq!(segments[0].rect.width, 3);
    }

    #[test]
    fn horizontal_lines_own_every_crossing() {
        let cells = [
            cell(0, 0, 10, 10),
            cell(10, 0, 10, 10),
            cell(0, 10, 10, 10),
            cell(10, 10, 10, 10),
        ];
        let (boxes, cells) = scenario(container(0, 0, 20, 20), &cells);
        let segments = resolve_for(&boxes, &cells, &LayoutStyle::default(), 2, LINE);
        assert_disjoint(&segments);
        let crossing = segments
            .iter()
            .filter(|s| {
                s.rect.x <= 10
                    && 10 < s.rect.x + s.rect.width as i32
                    && s.rect.y <= 10
                    && 10 < s.rect.y + s.rect.height as i32
            })
            .count();
        assert_eq!(crossing, 1);
        assert_eq!(segments[0].rect.y, 9);
        assert_eq!(segments[0].rect.height, 2);
    }

    #[test]
    fn transparent_or_zero_width_lines_produce_no_segments() {
        let cells = [cell(0, 0, 10, 10), cell(10, 0, 10, 10)];
        let (boxes, cells) = scenario(container(0, 0, 20, 10), &cells);
        assert!(resolve_for(&boxes, &cells, &LayoutStyle::default(), 0, LINE).is_empty());
        assert!(
            resolve_for(
                &boxes,
                &cells,
                &LayoutStyle::default(),
                1,
                Color::TRANSPARENT
            )
            .is_empty()
        );
    }
}
