use super::*;

#[test]
fn new_values_come_in_on_the_right() {
    assert_eq!(positions(&[0.0, 10.0], 10.0, 5), [(0.75, 1.0), (1.0, 0.0)]);
}

#[test]
fn shows_only_the_latest_values_that_fit() {
    assert_eq!(positions(&[9.0, 0.0, 5.0, 10.0], 10.0, 3), [(0.0, 1.0), (0.5, 0.5), (1.0, 0.0)]);
}

#[test]
fn values_outside_the_scale_stay_inside_the_chart() {
    assert_eq!(positions(&[-5.0, 50.0], 10.0, 2), [(0.0, 1.0), (1.0, 0.0)]);
    assert_eq!(positions(&[0.0, 0.0], 0.0, 2), [(0.0, 1.0), (1.0, 1.0)]);
}

#[test]
fn one_value_is_not_a_line_yet() {
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(10.0), px(10.0)));
    assert!(path(&positions(&[1.0], 1.0, 5), bounds, Shape::Line).is_none());
    assert!(path(&positions(&[1.0, 2.0], 2.0, 5), bounds, Shape::Area).is_some());
}
