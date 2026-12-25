//! The map: the ground, the arrows and where the nodes stand.

use std::time::Instant;

use gpui::{
    Bounds, Context, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px, size,
};
use gpui_component::{ActiveTheme, Theme};

use super::header::HEADER_HEIGHT;
use super::{DrawerState, Layout, MainWindow};
use crate::gui::map::{Arrow, Direction, Map, MapStyle, Point, Size, reveal};
use crate::gui::model::Flow;

const WIDE_STYLE: MapStyle = MapStyle {
    direction: Direction::LeftToRight,
    node: Size { width: 208., height: 96. },
    layer_gap: 56.,
    max_layer_gap: 120.,
    node_gap: 24.,
    margin: 24.,
};
const NARROW_STYLE: MapStyle = MapStyle {
    direction: Direction::TopToBottom,
    node: Size { width: 140., height: 60. },
    layer_gap: 32.,
    max_layer_gap: 48.,
    node_gap: 12.,
    margin: 12.,
};
const TRACK_WIDTH: Pixels = px(2.);
const FLOW_WIDTH: Pixels = px(3.);
const DASHES: [Pixels; 2] = [px(6.), px(5.)];
const HEAD_LENGTH: f32 = 9.;
const HEAD_WIDTH: f32 = 10.;
const DUNE_COUNT: usize = 7;
const DUNE_PIECES: usize = 48;
const DUNE_OPACITY: f32 = 0.45;

/// A line that is ready to be painted.
struct Stroke {
    points: Vec<Point>,
    width: Pixels,
    color: Hsla,
    is_dashed: bool,
}

struct ArrowHead {
    tip: Point,
    direction: Direction,
    color: Hsla,
}

impl MainWindow {
    pub(super) fn render_map(
        &mut self,
        layout: Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let style = match layout {
            Layout::Wide => WIDE_STYLE,
            Layout::Narrow => NARROW_STYLE,
        };
        let view = self.map_view(window);
        let map = Map::new(&self.model.stops(), view, &style);
        self.reveal_selection(&map, view, &style);

        let (strokes, heads) = self.arrow_shapes(&map, cx.theme());
        let arrows = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                strokes.iter().for_each(|stroke| paint_stroke(stroke, bounds, window));
                heads.iter().for_each(|head| paint_head(head, bounds, window));
            },
        );
        let nodes: Vec<_> = map
            .places
            .iter()
            .filter_map(|place| {
                let node = self.render_node(self.model.row(place.id)?, layout, cx);
                let node = node.w(px(style.node.width)).h(px(style.node.height));
                Some(node.absolute().left(px(place.corner.x)).top(px(place.corner.y)))
            })
            .collect();
        let ground = div()
            .relative()
            .flex_none()
            .w(px(map.size.width))
            .h(px(map.size.height))
            .child(arrows.absolute().size_full())
            .children(nodes);
        div()
            .id("map")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_scroll()
            .track_scroll(&self.map_scroll)
            .child(ground)
    }

    fn map_view(&self, window: &Window) -> Size {
        let window_size = window.viewport_size();
        let drawer = match self.drawer {
            DrawerState::Closed => super::drawer::CLOSED_HEIGHT,
            DrawerState::Open | DrawerState::Resizing => {
                super::drawer::fitting_height(self.drawer_height, window)
            }
        };
        let height = window_size.height - HEADER_HEIGHT - drawer;
        Size { width: window_size.width.into(), height: f32::from(height).max(0.) }
    }

    fn reveal_selection(&mut self, map: &Map, view: Size, style: &MapStyle) {
        if !std::mem::take(&mut self.must_reveal_selection) {
            return;
        }
        let Some(place) = self.model.selected().and_then(|id| map.place(id)) else { return };
        let offset = self.map_scroll.offset();
        let x = reveal(-f32::from(offset.x), place.corner.x, style.node.width, view.width, style.margin);
        let y = reveal(-f32::from(offset.y), place.corner.y, style.node.height, view.height, style.margin);
        self.map_scroll.set_offset(point(px(-x), px(-y)));
    }

    /// The empty tracks come first, so that no filled arrow is hidden by one.
    fn arrow_shapes(&self, map: &Map, theme: &Theme) -> (Vec<Stroke>, Vec<ArrowHead>) {
        let now = Instant::now();
        let mut strokes = Vec::new();
        let mut flows = Vec::new();
        let mut heads = Vec::new();
        for arrow in &map.arrows {
            let flow = self.model.flow(arrow.from, now);
            let head_color = match flow {
                Flow::Filled(share) if share >= 1. => theme.success,
                Flow::Filled(_) | Flow::Empty => theme.border,
                Flow::Broken => theme.danger,
            };
            let track = |color, is_dashed| Stroke {
                points: shorten(arrow, 1.),
                width: TRACK_WIDTH,
                color,
                is_dashed,
            };
            match flow {
                Flow::Empty => strokes.push(track(theme.border, false)),
                Flow::Broken => flows.push(track(theme.danger, true)),
                Flow::Filled(share) => {
                    strokes.push(track(theme.border, false));
                    let points = shorten(arrow, share);
                    let color = theme.success;
                    flows.push(Stroke { points, width: FLOW_WIDTH, color, is_dashed: false });
                }
            }
            if let Some(tip) = arrow.corners.last() {
                heads.push(ArrowHead { tip: *tip, direction: arrow.direction, color: head_color });
            }
        }
        strokes.append(&mut flows);
        (strokes, heads)
    }
}

/// Leaves room for the head, whose tip would otherwise be as wide as the line.
fn shorten(arrow: &Arrow, share: f32) -> Vec<Point> {
    let mut arrow = arrow.clone();
    if let Some(end) = arrow.corners.last_mut() {
        match arrow.direction {
            Direction::LeftToRight => end.x -= HEAD_LENGTH - 1.,
            Direction::TopToBottom => end.y -= HEAD_LENGTH - 1.,
        }
    }
    arrow.points(share)
}

fn paint_stroke(stroke: &Stroke, bounds: Bounds<Pixels>, window: &mut Window) {
    let mut builder = PathBuilder::stroke(stroke.width);
    if stroke.is_dashed {
        builder = builder.dash_array(&DASHES);
    }
    let mut points = stroke.points.iter().map(|corner| bounds.origin + point(px(corner.x), px(corner.y)));
    let Some(first) = points.next() else { return };
    builder.move_to(first);
    points.for_each(|corner| builder.line_to(corner));
    // A line without a length has no path, and nothing to paint.
    if let Ok(path) = builder.build() {
        window.paint_path(path, stroke.color);
    }
}

fn paint_head(head: &ArrowHead, bounds: Bounds<Pixels>, window: &mut Window) {
    let tip = bounds.origin + point(px(head.tip.x), px(head.tip.y));
    let (back, side) = match head.direction {
        Direction::LeftToRight => (point(px(-HEAD_LENGTH), px(0.)), point(px(0.), px(HEAD_WIDTH / 2.))),
        Direction::TopToBottom => (point(px(0.), px(-HEAD_LENGTH)), point(px(HEAD_WIDTH / 2.), px(0.))),
    };
    let mut builder = PathBuilder::fill();
    builder.add_polygon(&[tip, tip + back + side, tip + back - side], true);
    if let Ok(path) = builder.build() {
        window.paint_path(path, head.color);
    }
}

/// Faint lines behind everything, like the edges of dunes.
pub fn render_dunes(theme: &Theme) -> impl IntoElement + use<> {
    let color = theme.border.opacity(DUNE_OPACITY);
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut gpui::App| {
        let area = size(f32::from(bounds.size.width), f32::from(bounds.size.height));
        for dune in 0..DUNE_COUNT {
            let base = area.height * (dune as f32 + 0.6) / DUNE_COUNT as f32;
            let points = (0..=DUNE_PIECES).map(|piece| {
                let x = area.width * piece as f32 / DUNE_PIECES as f32;
                let phase = dune as f32 * 1.7;
                Point { x, y: base + 14. * (x / 210. + phase).sin() + 8. * (x / 97. + 2. * phase).sin() }
            });
            let stroke = Stroke { points: points.collect(), width: px(1.), color, is_dashed: false };
            paint_stroke(&stroke, bounds, window);
        }
    };
    canvas(|_, _, _| {}, paint).absolute().size_full()
}
