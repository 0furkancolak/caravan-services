use super::*;

#[test]
fn only_the_program_folder_of_an_application_counts() {
    assert!(lies_in_bundle(Path::new("/Applications/caravan-services.app/Contents/MacOS/caravan-services")));
    for other in [
        "/usr/local/bin/caravan-services",
        "/Applications/caravan-services.app/Contents/Resources/caravan-services",
        "/home/me/Contents/MacOS/caravan-services",
        "/Contents/MacOS/caravan-services",
        "caravan-services",
    ] {
        assert!(!lies_in_bundle(Path::new(other)), "{other}");
    }
}
