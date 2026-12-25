use super::*;

#[test]
fn sees_new_changed_and_removed_files_but_not_ignored_ones() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir_all(root.join("src/deep")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    let paths = vec![root.to_path_buf()];
    let empty = fingerprint(&paths);

    fs::write(root.join("target/out"), "x").unwrap();
    fs::write(root.join(".hidden"), "x").unwrap();
    assert_eq!(fingerprint(&paths), empty);

    let file = root.join("src/deep/main.rs");
    fs::write(&file, "one").unwrap();
    let first = fingerprint(&paths);
    assert_ne!(first, empty);
    fs::write(&file, "longer").unwrap();
    assert_ne!(fingerprint(&paths), first);
    fs::remove_file(&file).unwrap();
    assert_eq!(fingerprint(&paths), empty);
}

#[test]
fn gives_up_on_too_many_files() {
    let directory = tempfile::tempdir().unwrap();
    for number in 0..MAX_FILES {
        fs::write(directory.path().join(number.to_string()), "").unwrap();
    }
    assert_eq!(fingerprint(&[directory.path().to_path_buf()]), None);
}
