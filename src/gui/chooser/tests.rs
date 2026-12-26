use super::*;
use crate::config::Selection;

#[test]
fn a_path_may_start_with_the_home_directory() {
    let home = || Some(PathBuf::from("/home/me"));
    assert_eq!(expand_home("~/a/b.toml", home()), PathBuf::from("/home/me/a/b.toml"));
    assert_eq!(expand_home("/a/~/b.toml", home()), PathBuf::from("/a/~/b.toml"));
    assert_eq!(expand_home("~/b.toml", None), PathBuf::from("~/b.toml"));
}

#[test]
fn only_a_regular_file_is_read() {
    let directory = tempfile::tempdir().unwrap();
    let problem = |path: &Path| read_config(path, Selection::default()).err().unwrap();
    assert!(problem(directory.path()).contains("is not a file"));
    #[cfg(unix)]
    {
        let pipe = directory.path().join("pipe");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap();
        assert!(problem(&pipe).contains("is not a file"));
    }
    let not_found = if cfg!(windows) { "cannot find the file" } else { "No such file" };
    assert!(problem(&directory.path().join("missing.toml")).contains(not_found));
}
