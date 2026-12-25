use super::*;

const VIEW: Size = Size { width: 1000., height: 600. };
const STYLE: MapStyle = MapStyle {
    direction: Direction::LeftToRight,
    node: Size { width: 200., height: 80. },
    layer_gap: 40.,
    max_layer_gap: 100.,
    node_gap: 20.,
    margin: 20.,
};

fn stop(id: u64, dependencies: &[u64]) -> Stop {
    Stop { id: ServiceId(id), dependencies: dependencies.iter().copied().map(ServiceId).collect() }
}

fn layer(map: &Map, id: u64) -> usize {
    map.place(ServiceId(id)).unwrap().layer
}

#[test]
fn a_service_comes_after_its_last_dependency() {
    let map = Map::new(&[stop(0, &[]), stop(1, &[0]), stop(2, &[0, 1]), stop(3, &[9])], VIEW, &STYLE);
    assert_eq!([0, 1, 2, 3].map(|id| layer(&map, id)), [0, 1, 2, 0]);
    assert_eq!(map.arrows.len(), 3, "an unknown dependency has no arrow");
}

#[test]
fn services_stand_next_to_their_dependencies() {
    // In the given order, the arrows 0-3 and 1-2 would cross.
    let map = Map::new(&[stop(0, &[]), stop(1, &[]), stop(2, &[1]), stop(3, &[0])], VIEW, &STYLE);
    let y = |id| map.place(ServiceId(id)).unwrap().corner.y;
    assert!(y(0) < y(1) && y(3) < y(2));
}

#[test]
fn a_small_map_is_centered_and_a_large_one_grows_beyond_the_view() {
    let map = Map::new(&[stop(0, &[]), stop(1, &[0])], VIEW, &STYLE);
    let corners: Vec<Point> = map.places.iter().map(|place| place.corner).collect();
    assert_eq!(corners, [Point { x: 250., y: 260. }, Point { x: 550., y: 260. }]);
    assert_eq!(map.size, VIEW);

    let many: Vec<Stop> = (0..10).map(|id| stop(id, &[])).collect();
    let map = Map::new(&many, VIEW, &STYLE);
    assert_eq!(map.places[0].corner.y, STYLE.margin);
    assert_eq!(map.size.height, 10. * 100. - 20. + 2. * STYLE.margin);
}

#[test]
fn no_two_services_overlap_in_either_direction() {
    let stops: Vec<Stop> =
        (0..30).map(|id| if id < 6 { stop(id, &[]) } else { stop(id, &[id - 6, id / 2]) }).collect();
    for direction in [Direction::LeftToRight, Direction::TopToBottom] {
        let map = Map::new(&stops, Size { width: 300., height: 200. }, &MapStyle { direction, ..STYLE });
        for (index, a) in map.places.iter().enumerate() {
            assert!(a.corner.x >= STYLE.margin && a.corner.y >= STYLE.margin);
            for b in &map.places[index + 1..] {
                let is_apart = (a.corner.x - b.corner.x).abs() >= STYLE.node.width
                    || (a.corner.y - b.corner.y).abs() >= STYLE.node.height;
                assert!(is_apart, "{a:?} {b:?}");
            }
        }
    }
}

#[test]
fn a_part_of_an_arrow_starts_at_the_dependency() {
    let map = Map::new(&[stop(0, &[]), stop(1, &[0])], VIEW, &STYLE);
    let arrow = &map.arrows[0];
    let (start, end) = (Point { x: 450., y: 300. }, Point { x: 550., y: 300. });
    assert_eq!(arrow.corners, [start, end]);
    let whole = arrow.points(1.);
    assert_eq!((whole.first(), whole.last()), (Some(&start), Some(&end)));
    let half = arrow.points(0.5);
    assert_eq!((half.first(), half.last().map(|point| point.x)), (Some(&start), Some(500.)));
}

#[test]
fn a_long_arrow_runs_past_the_services_on_its_way() {
    // 0 -> 3 skips the layer of 1 and 2.
    let stops = [stop(0, &[]), stop(1, &[0]), stop(2, &[0]), stop(3, &[1, 2, 0])];
    for direction in [Direction::LeftToRight, Direction::TopToBottom] {
        let style = MapStyle { direction, ..STYLE };
        let map = Map::new(&stops, VIEW, &style);
        let arrow = map.arrows.iter().find(|arrow| arrow.from.0 == 0 && arrow.to.0 == 3).unwrap();
        assert_eq!(arrow.corners.len(), 4);
        for point in arrow.points(1.) {
            for id in [1, 2] {
                let corner = map.place(ServiceId(id)).unwrap().corner;
                let is_inside = (corner.x..corner.x + style.node.width).contains(&point.x)
                    && (corner.y..corner.y + style.node.height).contains(&point.y);
                assert!(!is_inside, "{point:?} lies on service {id}");
            }
        }
    }
}

#[test]
fn scrolls_only_as_far_as_needed() {
    assert_eq!(reveal(0., 100., 80., 300., 20.), 0., "already visible");
    assert_eq!(reveal(0., 500., 80., 300., 20.), 300., "below the view");
    assert_eq!(reveal(400., 100., 80., 300., 20.), 80., "above the view");
    assert_eq!(reveal(400., 100., 80., 50., 20.), 80., "larger than the view");
}
