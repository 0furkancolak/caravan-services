use super::*;

const A: ServiceId = ServiceId(0);
const B: ServiceId = ServiceId(1);
const C: ServiceId = ServiceId(2);

fn open(tabs: &Tabs) -> Vec<ServiceId> {
    tabs.services().collect()
}

#[test]
fn a_preview_gives_way_to_the_next_one_until_it_is_kept() {
    let mut tabs = Tabs::new();
    tabs.preview(A);
    tabs.preview(B);
    assert_eq!(open(&tabs), [B]);
    tabs.keep(B);
    tabs.preview(C);
    assert_eq!((open(&tabs), tabs.active()), (vec![B, C], LogChoice::Service(C)));
    tabs.preview(B);
    assert!(!tabs.is_preview(B) && tabs.active() == LogChoice::Service(B));
}

#[test]
fn closing_the_active_tab_shows_its_left_neighbor() {
    let mut tabs = Tabs::new();
    tabs.keep(A);
    tabs.keep(B);
    tabs.close(B);
    assert_eq!(tabs.active(), LogChoice::Service(A));
    tabs.close(A);
    assert_eq!((open(&tabs), tabs.active()), (vec![], LogChoice::All));
}

#[test]
fn next_goes_around_and_missing_services_disappear() {
    let mut tabs = Tabs::new();
    tabs.keep(A);
    tabs.show(LogChoice::All);
    tabs.show_next();
    assert_eq!(tabs.active(), LogChoice::History);
    tabs.show_next();
    assert_eq!(tabs.active(), LogChoice::Service(A));
    tabs.close_missing(|id| id != A);
    assert_eq!((open(&tabs), tabs.active()), (vec![], LogChoice::All));
}
