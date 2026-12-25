use super::*;

#[test]
fn dependencies_come_first() {
    let graph = Dependencies::from([
        ("api", vec!["db", "cache"]),
        ("cache", vec![]),
        ("db", vec![]),
        ("web", vec!["api"]),
    ]);
    assert_eq!(start_order(&graph), Ok(vec!["db", "cache", "api", "web"]));
}

#[test]
fn shared_dependency_is_not_a_cycle() {
    let graph =
        Dependencies::from([("a", vec!["b", "c"]), ("b", vec!["d"]), ("c", vec!["d"]), ("d", vec![])]);
    assert_eq!(start_order(&graph), Ok(vec!["d", "b", "c", "a"]));
}

#[test]
fn reports_only_the_services_in_the_cycle() {
    let graph = Dependencies::from([("a", vec!["b"]), ("b", vec!["c"]), ("c", vec!["d"]), ("d", vec!["b"])]);
    assert_eq!(start_order(&graph), Err(vec!["b", "c", "d", "b"]));
}

#[test]
fn self_dependency_is_a_cycle() {
    let graph = Dependencies::from([("a", vec!["a"])]);
    assert_eq!(start_order(&graph), Err(vec!["a", "a"]));
}
