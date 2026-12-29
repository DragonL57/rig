//! The repository's own scripts, run as a contributor runs them: a call without what the script
//! needs says how to call it, exits 2 and changes nothing. `models_sync.py` replaces the model
//! catalog's `data/` with what it copies, so it runs here as a copy of itself, beside a catalog
//! crate of its own: the repository's `data/` is never at stake, even when the script is wrong.
//! `install.sh` runs as a person runs it, its release a folder a stand-in `curl` copies from.

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use super::root;
use crate::common::home::{Home, output, text};

/// The copy's catalog in `home`: the providers its `popular.txt` lists first, and a file of
/// `data/` that a run which copies would remove.
fn catalog_beside(home: &Home) -> PathBuf {
    let scripts = home.path().join("scripts");
    let models = home.path().join("packages/providers/models");
    for dir in [&scripts, &models.join("data")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::copy(
        root().join("scripts/models_sync.py"),
        scripts.join("models_sync.py"),
    )
    .unwrap();
    std::fs::write(models.join("popular.txt"), "demo\n").unwrap();
    let kept = models.join("data/kept.toml");
    std::fs::write(&kept, "# built in\n").unwrap();
    kept
}

/// Whether `program` is on the `PATH`.
fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

#[test]
fn models_sync_without_a_clone_says_how_it_is_run_and_keeps_the_data() {
    if !installed("python3") {
        eprintln!("python3 is not installed: models_sync.py not run");
        return;
    }
    let home = Home::new();
    let kept = catalog_beside(&home);
    let empty = home.path().join("not-a-clone");
    std::fs::create_dir_all(&empty).unwrap();
    for args in [&[][..], &[empty.as_path()]] {
        let run = output(
            home.command("python3")
                .arg(home.path().join("scripts/models_sync.py"))
                .args(args),
        );
        let stderr = text(&run.stderr);
        assert_eq!(run.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(
            stderr
                .lines()
                .any(|line| line.starts_with("usage: ") && line.contains("models_sync.py")),
            "{args:?}: {stderr}"
        );
        assert!(!stderr.contains("Traceback"), "{args:?}: {stderr}");
        assert!(kept.is_file(), "{args:?} removed data/: {stderr}");
    }
}

/// A release in `home` for every machine, whose `rig` is a script, and the `PATH` that has its
/// `curl`: it copies the file a URL names.
fn release_beside(home: &Home) -> String {
    let (release, tools) = (home.path().join("release"), home.path().join("tools"));
    for dir in [&release, &tools] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let curl = format!(
        "#!/bin/sh\nwhile [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\n\
         cp '{}'/\"${{1##*/}}\" \"$out\"\n",
        release.display()
    );
    for (path, script) in [
        (tools.join("curl"), curl.as_str()),
        (release.join("rig"), "#!/bin/sh\necho rig 9.9.9\n"),
    ] {
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let packed = "for target in aarch64-apple-darwin x86_64-apple-darwin \
                  x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do \
                  tar -czf rig-cli-$target.tar.gz rig; done; \
                  { sha256sum *.gz || shasum -a 256 *.gz; } 2>/dev/null > SHA256SUMS";
    let packed = output(
        home.command("sh")
            .args(["-c", packed])
            .current_dir(&release),
    );
    assert!(packed.status.success(), "{}", text(&packed.stderr));
    format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", tools.display())
}

#[test]
fn the_installer_names_the_file_the_persons_own_shell_reads() {
    // The bug: every shell was told `~/.profile`, which a Mac's zsh never reads, so the next
    // terminal still had no `rig`.
    let bash = match cfg!(target_os = "macos") {
        // Its terminal opens login shells.
        true => "~/.bash_profile",
        false => "~/.bashrc",
    };
    for (shell, says) in [
        ("/bin/zsh", ">> ~/.zshrc"),
        ("/usr/bin/bash", bash),
        ("/opt/homebrew/bin/fish", "  fish_add_path "),
        ("/bin/dash", ">> ~/.profile"),
    ] {
        let home = Home::new();
        let path = release_beside(&home);
        let run = output(
            home.command("sh")
                .arg(root().join("scripts/install.sh"))
                .env("PATH", path)
                .env("SHELL", shell),
        );
        let (stdout, stderr) = (text(&run.stdout), text(&run.stderr));
        assert!(run.status.success(), "{shell}: {stdout}{stderr}");
        assert!(stdout.contains("Installed rig 9.9.9 to"), "{stdout}");
        assert!(stdout.contains(says), "{shell}: {stdout}");
        assert!(home.path().join(".local/bin/rig").is_file(), "{stdout}");
    }
}

#[test]
fn the_installer_sends_a_system_with_no_archive_for_it_where_rig_is_had() {
    for (system, machine, says) in [
        // Git Bash, which rig for Windows needs; it is in beta, and was said not to be there.
        (
            "MINGW64_NT-10.0-26200",
            "x86_64",
            "https://github.com/DragonL57/rig/blob/main/docs/install.md#windows",
        ),
        // The package's name: cargo finds none called `rig`.
        (
            "Linux",
            "riscv64",
            "cargo install --locked --git https://github.com/DragonL57/rig rig-cli",
        ),
    ] {
        let home = Home::new();
        let path = release_beside(&home);
        let uname = home.path().join("tools/uname");
        let answers = format!("#!/bin/sh\n[ \"$1\" = -m ] && echo {machine} || echo {system}\n");
        std::fs::write(&uname, answers).unwrap();
        std::fs::set_permissions(&uname, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = output(
            home.command("sh")
                .arg(root().join("scripts/install.sh"))
                .env("PATH", path),
        );
        let stderr = text(&run.stderr);
        assert_eq!(run.status.code(), Some(1), "{system}: {stderr}");
        assert!(stderr.contains(says), "{system}: {stderr}");
        assert!(!home.path().join(".local/bin/rig").exists(), "{system}");
    }
}
