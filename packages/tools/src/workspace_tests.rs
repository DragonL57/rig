use std::path::Path;

use super::*;
use crate::testing::Scratch;

fn failed(result: Result<PathBuf, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn relative_paths_resolve_against_the_root_by_name() {
    let dir = Scratch::new();
    let workspace = Workspace::new(dir.path()).unwrap();
    let root = workspace.root().to_path_buf();
    assert_eq!(
        workspace.readable("src/./lib.rs").unwrap(),
        root.join("src/lib.rs")
    );
    assert_eq!(
        workspace.readable("src/../Cargo.toml").unwrap(),
        root.join("Cargo.toml")
    );
    assert_eq!(workspace.readable("  a.txt ").unwrap(), root.join("a.txt"));
}

#[test]
fn an_empty_path_is_refused() {
    let dir = Scratch::new();
    let workspace = Workspace::new(dir.path()).unwrap();
    assert_eq!(failed(workspace.readable("  ")), "the path is empty");
}

#[test]
fn absolute_paths_are_readable_anywhere_but_writable_only_inside() {
    let dir = Scratch::new();
    let workspace = Workspace::new(dir.path().join(".")).unwrap();
    let outside = std::env::temp_dir().join("elsewhere.txt");
    let shown = outside.to_str().unwrap();
    assert_eq!(workspace.readable(shown).unwrap(), outside);
    assert!(failed(workspace.writable(shown)).contains("outside the workspace"));
    assert!(failed(workspace.writable("../escape.txt")).contains("outside the workspace"));
    let inside = workspace.root().join("new/dir/file.rs");
    assert_eq!(workspace.writable("new/dir/file.rs").unwrap(), inside);
    assert_eq!(
        workspace.writable(inside.to_str().unwrap()).unwrap(),
        inside
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_root_is_not_writable() {
    let dir = Scratch::new();
    let elsewhere = Scratch::new();
    std::fs::create_dir_all(dir.path().join("root")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("root/out")).unwrap();
    let workspace = Workspace::new(dir.path().join("root")).unwrap();
    assert!(failed(workspace.writable("out/file.txt")).contains("outside the workspace"));
}

#[cfg(unix)]
#[test]
fn a_write_through_a_symlink_inside_lands_on_its_target() {
    let dir = Scratch::new();
    let target = dir.file("real.txt", "x");
    std::os::unix::fs::symlink(&target, dir.path().join("link.txt")).unwrap();
    let workspace = Workspace::new(dir.path()).unwrap();
    assert_eq!(
        workspace.writable("link.txt").unwrap(),
        workspace.root().join("real.txt")
    );
}

#[test]
fn reports_show_paths_relative_to_the_root() {
    let dir = Scratch::new();
    let workspace = Workspace::new(dir.path()).unwrap();
    let root = workspace.root().to_path_buf();
    assert_eq!(workspace.shown(&root), ".");
    assert_eq!(
        workspace.shown(&root.join("src").join("lib.rs")),
        "src/lib.rs"
    );
    let outside = std::env::temp_dir().join("x.txt");
    assert_eq!(workspace.shown(&outside), written(&outside));
}

#[cfg(unix)]
#[test]
fn a_denied_path_is_refused_however_it_is_reached() {
    let dir = Scratch::new();
    let secret = Scratch::new();
    let key = secret.file("rig/credentials", "sk-or-secret");
    let sessions = secret.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let workspace = Workspace::new(dir.path())
        .unwrap()
        .denying([key.clone(), sessions.clone()]);
    for path in [&key, &sessions.join("1-ab.jsonl")] {
        let message = failed(workspace.readable(path.to_str().unwrap()));
        assert!(message.ends_with("is off limits to the tools"), "{message}");
        assert!(failed(workspace.writable(path.to_str().unwrap())).contains("off limits"));
    }
    {
        std::os::unix::fs::symlink(&key, dir.path().join("innocent.txt")).unwrap();
        assert!(failed(workspace.readable("innocent.txt")).contains("off limits"));
    }
    assert!(workspace.readable("anything-else.txt").is_ok());
}

/// The system follows such a link, so a write by it would land outside: only a name that is not
/// there is taken as it is written.
#[cfg(unix)]
#[test]
fn a_link_whose_way_is_longer_than_a_path_may_be_is_refused() {
    let (dir, outside) = (Scratch::new(), Scratch::new());
    outside.file("key", "sk-or-secret");
    dir.long_way("d", outside.path());
    let workspace = Workspace::new(dir.path()).unwrap();
    for path in ["d/key", "d/new.txt", "d/new/deep.txt"] {
        assert!(workspace.writable(path).is_err(), "{path}");
        assert!(workspace.removable(path).is_err(), "{path}");
    }
    let workspace = workspace.denying([outside.path().to_path_buf()]);
    assert!(workspace.readable("d/key").is_err());
}

/// A link that leads nowhere is a name like any other: it may be deleted, or a file put in its
/// place. Nothing can be made under it, and where it leads may be made meanwhile.
#[cfg(unix)]
#[test]
fn a_link_that_leads_nowhere_is_a_name_and_not_a_folder() {
    let dir = Scratch::new();
    std::os::unix::fs::symlink("gone", dir.path().join("link")).unwrap();
    let workspace = Workspace::new(dir.path())
        .unwrap()
        .denying([dir.path().join("config")]);
    let link = workspace.root().join("link");
    assert_eq!(workspace.writable("link").unwrap(), link);
    assert_eq!(workspace.removable("link").unwrap(), link);
    assert!(failed(workspace.writable("link/a.txt")).contains("cannot be told"));
}

/// What the model reads of a Windows path is what it may write in a command: no backslash for the
/// shell to take as an escape, and nothing of the system's long form.
#[test]
fn a_windows_path_is_written_with_slashes() {
    assert_eq!(slashed(r"C:\Users\ann\work"), "C:/Users/ann/work");
    assert_eq!(slashed(r"\\?\UNC\server\share\x"), "//server/share/x");
    assert_eq!(slashed(r"\\?\C:\long"), "C:/long");
    assert_eq!(slashed("src/lib.rs"), "src/lib.rs");
}

#[test]
fn a_path_as_gits_bash_prints_it_is_on_its_drive() {
    assert_eq!(drive("/c/work/a.rs").as_deref(), Some("C:/work/a.rs"));
    assert_eq!(drive("/d").as_deref(), Some("D:/"));
    for other in ["/tmp/a", "c/work", "/", "/1/x", "//server/share"] {
        assert_eq!(drive(other), None, "{other}");
    }
}

/// Windows reads these as another file, so the check of its name would be passed by.
#[test]
fn a_name_that_is_another_files_is_seen() {
    let seen = |path: &str| Path::new(path).components().any(aliased);
    for path in [
        "key::$DATA",
        ".git./hooks/pre-commit",
        ".git /config",
        "a/b:stream",
    ] {
        assert!(seen(path), "{path}");
    }
    for path in ["src/lib.rs", "../.git/config", "./a", ".hidden", "a..b"] {
        assert!(!seen(path), "{path}");
    }
}

/// Only to look for a file on a share is to connect to its server, so it is known by its text.
#[test]
fn a_windows_path_to_another_computer_or_a_device_is_seen() {
    let drive = [r"C:\work".to_string(), r"C:\Users\ann".to_string()];
    for path in [
        "//evil.example/s/x",
        r"\\evil.example\s\x",
        r"/\evil.example/s",
        "//evil.example",
        r"\\?\UNC\evil.example\s\x",
        "//?/UNC/evil.example/s/x",
        "//?/C:/../UNC/evil.example/s/x",
        "//./pipe/x",
        r"\\.\C:\work\x",
    ] {
        assert!(strays(path, &drive), "{path}");
    }
    for path in [r"C:\work\a.rs", "D:/x", r"\\?\C:\long", r"\work", "a//b"] {
        assert!(!strays(path, &drive), "{path}");
    }
}

#[test]
fn a_project_or_a_home_on_a_share_keeps_that_share_alone() {
    let own = [
        r"\\Corp\Work\app".to_string(),
        r"\\?\UNC\files\ann".to_string(),
    ];
    for path in [
        r"\\corp\work\app\src\a.rs",
        "//corp/work/other",
        r"\\files\ann\.rig\x",
    ] {
        assert!(!strays(path, &own), "{path}");
    }
    for path in [
        r"\\corp\else\x",
        r"\\evil\work\x",
        "//?/UNC/corp/work/../../evil/s/x",
    ] {
        assert!(strays(path, &own), "{path}");
    }
    let device = ["//?/UNC/corp/work".to_string()];
    assert!(strays("//?/UNC/evil/s", &device));
}

#[cfg(windows)]
#[test]
fn a_path_on_another_computer_is_refused_before_it_is_looked_for() {
    let dir = Scratch::new();
    let workspace = Workspace::new(dir.path()).unwrap();
    for path in ["//rig.invalid/share/x", "//./pipe/x"] {
        let message = failed(workspace.readable(path));
        assert!(message.contains("on another computer"), "{message}");
        assert_eq!(failed(workspace.writable(path)), message);
    }
}
