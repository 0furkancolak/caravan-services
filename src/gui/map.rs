//! Places the services on the map: every service in the layer after its last dependency.
//! Knows nothing about drawing; all lengths are pixels.

use std::collections::BTreeMap;

use crate::supervisor::ServiceId;

#[cfg(test)]
mod tests;

/// Each curve of an arrow is drawn with this many straight pieces.
const CURVE_PIECES: usize = 24;
/// The room that an arrow takes in a layer that it only passes.
const LANE_WIDTH: f32 = 16.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The layers stand side by side.
    LeftToRight,
    /// The layers lie below each other, for a narrow window.
    TopToBottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// The measures of a map.
#[derive(Debug, Clone, Copy)]
pub struct MapStyle {
    pub direction: Direction,
    pub node: Size,
    /// The least room for the arrows between two layers. It grows when there is space.
    pub layer_gap: f32,
    pub max_layer_gap: f32,
    pub node_gap: f32,
    pub margin: f32,
}

/// A service and its dependencies. Dependencies must come earlier in the list.
#[derive(Debug, Clone)]
pub struct Stop {
    pub id: ServiceId,
    pub dependencies: Vec<ServiceId>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub id: ServiceId,
    pub layer: usize,
    /// The upper left corner.
    pub corner: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrow {
    pub from: ServiceId,
    pub to: ServiceId,
    /// The start, both ends of the lane in every layer on the way, and the end.
    pub corners: Vec<Point>,
    pub direction: Direction,
}

pub struct Map {
    /// Layer after layer.
    pub places: Vec<Place>,
    pub arrows: Vec<Arrow>,
    /// At least as large as the view.
    pub size: Size,
}

/// What stands in a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Slot {
    Service(ServiceId),
    /// An arrow on its way to a later layer, so that it does not run behind a service.
    Lane {
        from: ServiceId,
        to: ServiceId,
    },
}

/// Where a slot begins along the arrows, and its middle across them.
#[derive(Debug, Clone, Copy)]
struct Position {
    along: f32,
    middle: f32,
}

impl Map {
    pub fn new(stops: &[Stop], view: Size, style: &MapStyle) -> Self {
        let layers = layers(stops);
        let positions = positions(&layers, view, style);
        let places = places(&layers, &positions, style);
        let arrows = arrows(stops, &layers, &positions, style);
        let far_edge = |corner: fn(&Place) -> f32, length: f32| {
            places.iter().map(corner).fold(0_f32, f32::max) + length + style.margin
        };
        let size = Size {
            width: far_edge(|place| place.corner.x, style.node.width).max(view.width),
            height: far_edge(|place| place.corner.y, style.node.height).max(view.height),
        };
        Self { places, arrows, size }
    }

    pub fn place(&self, id: ServiceId) -> Option<&Place> {
        self.places.iter().find(|place| place.id == id)
    }
}

impl Arrow {
    /// The first part of the arrow, as corners of a line. A `share` of 1 is the whole arrow.
    pub fn points(&self, share: f32) -> Vec<Point> {
        let curves = self.corners.len().saturating_sub(1);
        let done = share.clamp(0., 1.) * (curves * CURVE_PIECES) as f32;
        let mut points: Vec<Point> = (0..=done as usize).map(|piece| self.at(piece as f32)).collect();
        points.push(self.at(done));
        points
    }

    /// The point after so many pieces.
    fn at(&self, pieces: f32) -> Point {
        let curve = ((pieces / CURVE_PIECES as f32) as usize).min(self.corners.len() - 2);
        let (start, end) = (self.corners[curve], self.corners[curve + 1]);
        curve_point(start, end, self.direction, pieces / CURVE_PIECES as f32 - curve as f32)
    }
}

/// A curve that leaves and arrives in the direction of the map.
fn curve_point(start: Point, end: Point, direction: Direction, position: f32) -> Point {
    let middle = Point { x: (start.x + end.x) / 2., y: (start.y + end.y) / 2. };
    let (first, second) = match direction {
        Direction::LeftToRight => (Point { x: middle.x, ..start }, Point { x: middle.x, ..end }),
        Direction::TopToBottom => (Point { y: middle.y, ..start }, Point { y: middle.y, ..end }),
    };
    let rest = 1. - position;
    let weights =
        [rest.powi(3), 3. * rest.powi(2) * position, 3. * rest * position.powi(2), position.powi(3)];
    let points = [start, first, second, end];
    let sum = |part: fn(&Point) -> f32| {
        points.iter().zip(weights).map(|(point, weight)| part(point) * weight).sum()
    };
    Point { x: sum(|point| point.x), y: sum(|point| point.y) }
}

/// Layer after layer.
pub fn reading_order(stops: &[Stop]) -> Vec<ServiceId> {
    layers(stops).into_iter().flatten().filter_map(Slot::service).collect()
}

impl Slot {
    fn service(self) -> Option<ServiceId> {
        match self {
            Self::Service(id) => Some(id),
            Self::Lane { .. } => None,
        }
    }

    fn extent(self, node_across: f32) -> f32 {
        match self {
            Self::Service(_) => node_across,
            Self::Lane { .. } => LANE_WIDTH,
        }
    }
}

/// The slots of each layer from top to bottom.
fn layers(stops: &[Stop]) -> Vec<Vec<Slot>> {
    let mut layer_of: BTreeMap<ServiceId, usize> = BTreeMap::new();
    let mut layers: Vec<Vec<Slot>> = Vec::new();
    for stop in stops {
        let known = stop.dependencies.iter().filter_map(|id| Some((*id, *layer_of.get(id)?)));
        let known: Vec<(ServiceId, usize)> = known.collect();
        let layer = known.iter().map(|(_, layer)| layer + 1).max().unwrap_or(0);
        layer_of.insert(stop.id, layer);
        layers.resize_with(layers.len().max(layer + 1), Vec::new);
        layers[layer].push(Slot::Service(stop.id));
        for (from, first_layer) in known {
            for passed in &mut layers[first_layer + 1..layer] {
                passed.push(Slot::Lane { from, to: stop.id });
            }
        }
    }
    sort_layers(&mut layers, stops);
    layers
}

/// Next to what it comes from, a slot needs fewer arrows that cross each other.
fn sort_layers(layers: &mut [Vec<Slot>], stops: &[Stop]) {
    let mut previous: BTreeMap<Slot, f32> = BTreeMap::new();
    for layer in layers {
        let mean = |slot: &Slot| {
            let positions = sources(*slot, stops).into_iter().filter_map(|source| previous.get(&source));
            let positions: Vec<f32> = positions.copied().collect();
            positions.iter().sum::<f32>() / positions.len().max(1) as f32
        };
        layer.sort_by(|a, b| mean(a).total_cmp(&mean(b)));
        let count = layer.len() as f32;
        let positions = layer.iter().enumerate();
        previous = positions.map(|(index, slot)| (*slot, (index as f32 + 0.5) / count)).collect();
    }
}

/// The slots of the layer before that lead to this one, and some that do not exist.
fn sources(slot: Slot, stops: &[Stop]) -> Vec<Slot> {
    let sources_of = |from: ServiceId, to: ServiceId| [Slot::Service(from), Slot::Lane { from, to }];
    match slot {
        Slot::Lane { from, to } => sources_of(from, to).to_vec(),
        Slot::Service(id) => {
            let dependencies = stops.iter().filter(|stop| stop.id == id).flat_map(|stop| &stop.dependencies);
            dependencies.flat_map(|from| sources_of(*from, id)).collect()
        }
    }
}

/// "Along" is the direction of the arrows and "across" the direction of a layer.
fn along_and_across(size: Size, direction: Direction) -> (f32, f32) {
    match direction {
        Direction::LeftToRight => (size.width, size.height),
        Direction::TopToBottom => (size.height, size.width),
    }
}

fn point_at(along: f32, across: f32, direction: Direction) -> Point {
    match direction {
        Direction::LeftToRight => Point { x: along, y: across },
        Direction::TopToBottom => Point { x: across, y: along },
    }
}

fn positions(layers: &[Vec<Slot>], view: Size, style: &MapStyle) -> Vec<Vec<Position>> {
    let (view_along, view_across) = along_and_across(view, style.direction);
    let (node_along, node_across) = along_and_across(style.node, style.direction);

    let gaps = layers.len().saturating_sub(1) as f32;
    let free = view_along - 2. * style.margin - layers.len() as f32 * node_along;
    let layer_gap = (free / gaps.max(1.)).clamp(style.layer_gap, style.max_layer_gap);
    let length = layers.len() as f32 * node_along + gaps * layer_gap;
    let extent = |layer: &Vec<Slot>| {
        let slots: f32 = layer.iter().map(|slot| slot.extent(node_across) + style.node_gap).sum();
        slots - style.node_gap
    };
    let widest = layers.iter().map(extent).fold(0_f32, f32::max);
    let first_along = ((view_along - length) / 2.).max(style.margin);
    let center = (view_across / 2.).max(style.margin + widest / 2.);

    let mut positions = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        let along = first_along + index as f32 * (node_along + layer_gap);
        let mut across = center - extent(layer) / 2.;
        let mut in_layer = Vec::new();
        for slot in layer {
            let slot_extent = slot.extent(node_across);
            in_layer.push(Position { along, middle: across + slot_extent / 2. });
            across += slot_extent + style.node_gap;
        }
        positions.push(in_layer);
    }
    positions
}

fn places(layers: &[Vec<Slot>], positions: &[Vec<Position>], style: &MapStyle) -> Vec<Place> {
    let (_, node_across) = along_and_across(style.node, style.direction);
    let mut places = Vec::new();
    for (layer, (slots, positions)) in layers.iter().zip(positions).enumerate() {
        for (slot, position) in slots.iter().zip(positions) {
            let Some(id) = slot.service() else { continue };
            let corner = point_at(position.along, position.middle - node_across / 2., style.direction);
            places.push(Place { id, layer, corner });
        }
    }
    places
}

fn arrows(stops: &[Stop], layers: &[Vec<Slot>], positions: &[Vec<Position>], style: &MapStyle) -> Vec<Arrow> {
    let (node_along, _) = along_and_across(style.node, style.direction);
    let slots = || layers.iter().flatten().zip(positions.iter().flatten());
    let mut arrows = Vec::new();
    for stop in stops {
        for from in &stop.dependencies {
            let (from, to) = (*from, stop.id);
            if !stops.iter().any(|stop| stop.id == from) {
                continue;
            }
            // Layer after layer, so the corners are already in order.
            let mut corners = Vec::new();
            for (slot, Position { along, middle }) in slots() {
                let front = point_at(*along, *middle, style.direction);
                let back = point_at(along + node_along, *middle, style.direction);
                match slot {
                    Slot::Service(id) if *id == from => corners.push(back),
                    Slot::Service(id) if *id == to => corners.push(front),
                    lane if *lane == (Slot::Lane { from, to }) => corners.extend([front, back]),
                    _ => {}
                }
            }
            arrows.push(Arrow { from, to, corners, direction: style.direction });
        }
    }
    arrows
}

/// The scroll position closest to the current one that shows a node with some room around it.
pub fn reveal(scrolled: f32, start: f32, length: f32, view: f32, margin: f32) -> f32 {
    let highest = (start - margin).max(0.);
    let lowest = (start + length + margin - view).max(0.).min(highest);
    scrolled.clamp(lowest, highest)
}
