use super::*;

#[test]
fn small_values_stay_low_and_large_ones_fit() {
    assert_eq!(heights([0., 1., 2.].into_iter(), 10.), [0., 0.1, 0.2]);
    assert_eq!(heights([50., 200.].into_iter(), 10.), [0.25, 1.]);
    assert!(heights(std::iter::empty(), 10.).is_empty());
}
