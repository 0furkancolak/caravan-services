//! A line chart of recent values, drawn with straight pieces.

#[cfg(test)]
mod tests;

use gpui::{Bounds, Hsla, Path, PathBuilder, Pixels, Point, Styled, Window, canvas, fill, point, px, size};

const LINE_WIDTH: f32 = 1.5;
const AREA_OPACITY: f32 = 0.18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Line,
    Area,
}

/// `capacity` is the number of values that fill the whole width. New values come in on the right.
pub fn chart(values: Vec<f32>, top: f32, capacity: usize, line: Hsla, grid: Hsla) -> impl gpui::IntoElement {
    let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut gpui::App| {
        paint_grid(bounds, grid, window);
        let points = positions(&values, top, capacity);
        if let Some(area) = path(&points, bounds, Shape::Area) {
            window.paint_path(area, line.opacity(AREA_OPACITY));
        }
        if let Some(outline) = path(&points, bounds, Shape::Line) {
            window.paint_path(outline, line);
        }
    };
    canvas(|_, _, _| (), paint).size_full()
}

/// Places the values in a square from 0 to 1, with the origin at the top left.
fn positions(values: &[f32], top: f32, capacity: usize) -> Vec<(f32, f32)> {
    let steps = capacity.max(2) - 1;
    let shown = &values[values.len().saturating_sub(steps + 1)..];
    let first_step = steps + 1 - shown.len();
    let height_of = |value: f32| if top > 0.0 { (value / top).clamp(0.0, 1.0) } else { 0.0 };
    let place =
        |(index, value): (usize, &f32)| ((first_step + index) as f32 / steps as f32, 1.0 - height_of(*value));
    shown.iter().enumerate().map(place).collect()
}

fn path(points: &[(f32, f32)], bounds: Bounds<Pixels>, shape: Shape) -> Option<Path> {
    let on_screen = |(x, y): (f32, f32)| -> Point<Pixels> {
        point(bounds.left() + bounds.size.width * x, bounds.top() + bounds.size.height * y)
    };
    let [first, .., last] = *points else { return None };
    let mut builder = match shape {
        Shape::Line => PathBuilder::stroke(px(LINE_WIDTH)),
        Shape::Area => PathBuilder::fill(),
    };
    builder.move_to(on_screen(first));
    points.iter().skip(1).for_each(|place| builder.line_to(on_screen(*place)));
    if shape == Shape::Area {
        builder.line_to(on_screen((last.0, 1.0)));
        builder.line_to(on_screen((first.0, 1.0)));
        builder.close();
    }
    builder.build().ok()
}

fn paint_grid(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    for height in [0.0, 0.5, 1.0] {
        let top = bounds.top() + (bounds.size.height - px(1.0)) * height;
        let line = Bounds::new(point(bounds.left(), top), size(bounds.size.width, px(1.0)));
        window.paint_quad(fill(line, color));
    }
}
