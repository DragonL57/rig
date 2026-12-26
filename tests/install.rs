use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-install-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sha256_hex(path: &Path) -> String {
    let output = Command::new("sha256sum").arg(path).output().expect("sha256sum");
    assert!(output.status.success(), "sha256sum failed");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .expect("hash")
        .to_string()
}

fn host_target() -> &'static str {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else {
        panic!("unsupported host target for install tests");
    }
}

fn make_release(root: &Path, version: &str, target: &str) -> PathBuf {
    let tag = format!("v{version}");
    let release_dir = root.join("downloads").join(&tag);
    std::fs::create_dir_all(&release_dir).expect("release dir");
    let stage = root.join("stage");
    let package = stage.join(format!("rig-{version}-{target}"));
    std::fs::create_dir_all(package.join("harness")).expect("package dir");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'rig {version}'; exit 0; fi\necho 'rig {version}'\n"
    );
    let binary = package.join("rig");
    std::fs::write(&binary, script).expect("write binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    std::fs::write(
        package.join("harness").join("contract.md"),
        format!("---\nversion: 1\n---\n# Contract {version}\n"),
    )
    .expect("write contract");
    let tarball = release_dir.join(format!("rig-{version}-{target}.tar.gz"));
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&tarball)
        .arg("-C")
        .arg(&stage)
        .arg(format!("rig-{version}-{target}"))
        .status()
        .expect("tar");
    assert!(status.success(), "tar create failed");
    let checksum = sha256_hex(&tarball);
    let decoy = "0".repeat(64);
    let sums = format!(
        "{decoy}  rig-{version}-decoy-target.tar.gz\n{checksum}  rig-{version}-{target}.tar.gz\n"
    );
    std::fs::write(release_dir.join("SHA256SUMS"), sums).expect("write sums");
    tarball
}

fn run_install(root: &Path, install_dir: &Path, extra_env: &[(&str, &str)]) -> Output {
    let mut command = Command::new("sh");
    command
        .arg(repo_root().join("install.sh"))
        .current_dir(root)
        .env("RIG_VERSION", "0.1.0")
        .env("RIG_INSTALL_DIR", install_dir)
        .env("RIG_DOWNLOAD_BASE", format!("file://{}", root.join("downloads").display()))
        .env("RIG_NO_MODIFY_PATH", "1")
        .env("SHELL", "/bin/bash")
        .env("HOME", root.join("home"));
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.output().expect("run install.sh")
}

fn installed_version(binary: &Path) -> String {
    let output = Command::new(binary).arg("--version").output().expect("installed rig");
    assert!(output.status.success(), "installed rig --version failed");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn install_from_local_tarball_verifies_selected_line_and_installs_both_paths() {
    let root = temp_dir("local");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = install_dir.join("bin").join("rig");
    let contract = install_dir.join("share").join("rig").join("harness").join("contract.md");
    assert!(binary.is_file(), "binary installed at {}", binary.display());
    assert!(contract.is_file(), "harness installed at {}", contract.display());
    let version = Command::new(&binary).arg("--version").output().expect("installed rig");
    assert!(version.status.success());
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "rig 0.1.0");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let harness_target = install_dir.join("share").join("rig").join("harness");
    let success_line = format!(
        "installed rig 0.1.0 to {}; harness at {}",
        binary.display(),
        harness_target.display()
    );
    assert!(stdout.contains(&success_line), "stdout: {stdout}");
    let export_line = format!("export PATH=\"{}:$PATH\"", install_dir.join("bin").display());
    assert!(stdout.contains("add this line to your shell config:"), "stdout: {stdout}");
    assert!(stdout.contains(&export_line), "stdout prints export line: {stdout}");
}

#[test]
fn bad_checksum_fails_naming_the_checksum_and_leaves_no_binary() {
    let root = temp_dir("bad-checksum");
    let target = host_target();
    let tarball = make_release(&root, "0.1.0", target);
    let release_dir = tarball.parent().unwrap();
    let sums = format!("{}  {}\n", "f".repeat(64), tarball.file_name().unwrap().to_string_lossy());
    std::fs::write(release_dir.join("SHA256SUMS"), sums).expect("write bad sums");
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[]);
    assert!(!output.status.success(), "bad checksum must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.to_lowercase().contains("checksum"), "stderr names the checksum: {stderr}");
    assert!(!install_dir.join("bin").join("rig").exists(), "no binary installed on failure");
}

#[test]
fn unsupported_platform_fails_naming_the_platform() {
    let root = temp_dir("platform");
    let fake_bin = root.join("fake-bin");
    std::fs::create_dir_all(&fake_bin).expect("fake bin");
    let uname = fake_bin.join("uname");
    std::fs::write(&uname, "#!/bin/sh\nif [ \"$1\" = \"-s\" ]; then echo Plan9; else echo mips64; fi\n")
        .expect("write fake uname");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&uname, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let path = format!("{}:{}", fake_bin.display(), std::env::var("PATH").unwrap_or_default());
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[("PATH", path.as_str())]);
    assert!(!output.status.success(), "unsupported platform must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Plan9"), "stderr names the platform: {stderr}");
}

#[test]
fn path_edit_appends_once_and_rerun_is_idempotent() {
    let root = temp_dir("path-edit");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let bashrc = home.join(".bashrc");
    std::fs::write(&bashrc, "# existing\n").expect("bashrc");
    let install_dir = root.join("prefix");
    let path = "/usr/bin:/bin".to_string();
    let envs = [("SHELL", "/bin/bash"), ("PATH", path.as_str()), ("RIG_NO_MODIFY_PATH", "")];
    let first = run_install(&root, &install_dir, &envs);
    assert!(
        first.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );
    let text = std::fs::read_to_string(&bashrc).expect("bashrc");
    let line = format!("export PATH=\"{}:$PATH\"", install_dir.join("bin").display());
    assert_eq!(text.matches(&line).count(), 1, "one PATH line appended: {text}");
    assert_eq!(text.matches("# rig").count(), 1, "one rig marker appended: {text}");
    let stdout = String::from_utf8_lossy(&first.stdout);
    assert!(
        stdout.contains(&format!("updated {}", bashrc.display())),
        "stdout names the updated config: {stdout}"
    );
    assert!(
        stdout.contains(&format!("source {}", bashrc.display())),
        "stdout names the source command: {stdout}"
    );
    let second = run_install(&root, &install_dir, &envs);
    assert!(second.status.success(), "rerun succeeds");
    let text = std::fs::read_to_string(&bashrc).expect("bashrc");
    assert_eq!(text.matches(&line).count(), 1, "rerun appends nothing: {text}");
    assert_eq!(text.matches("# rig").count(), 1, "rerun adds no marker: {text}");
}

#[test]
fn version_with_v_prefix_installs_from_v_tag() {
    let root = temp_dir("v-prefix");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[("RIG_VERSION", "v0.1.0")]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = install_dir.join("bin").join("rig");
    assert_eq!(installed_version(&binary), "rig 0.1.0");
}

#[test]
fn tar_member_with_parent_segment_is_rejected_before_extraction() {
    let root = temp_dir("tar-escape");
    let target = host_target();
    let version = "0.1.0";
    let release_dir = root.join("downloads").join("v0.1.0");
    std::fs::create_dir_all(&release_dir).expect("release dir");
    let stage = root.join("stage");
    let package = stage.join(format!("rig-{version}-{target}"));
    std::fs::create_dir_all(package.join("harness")).expect("package dir");
    std::fs::write(package.join("rig"), "#!/bin/sh\necho rig\n").expect("write binary");
    std::fs::write(package.join("harness").join("contract.md"), "contract\n")
        .expect("write contract");
    std::fs::write(stage.join("escaped.txt"), "escaped\n").expect("write escaped");
    let tarball = release_dir.join(format!("rig-{version}-{target}.tar.gz"));
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&tarball)
        .arg("-C")
        .arg(&stage)
        .arg("--transform=s|^escaped.txt|../escaped.txt|")
        .arg(format!("rig-{version}-{target}"))
        .arg("escaped.txt")
        .status()
        .expect("tar");
    assert!(status.success(), "tar create failed");
    let checksum = sha256_hex(&tarball);
    std::fs::write(
        release_dir.join("SHA256SUMS"),
        format!("{checksum}  rig-{version}-{target}.tar.gz\n"),
    )
    .expect("write sums");
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[]);
    assert!(!output.status.success(), "unsafe tar member must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unsafe tarball member"), "stderr names the check: {stderr}");
    assert!(stderr.contains("../escaped.txt"), "stderr names the member: {stderr}");
    assert!(!install_dir.join("bin").join("rig").exists(), "nothing installed on failure");
}

#[test]
fn missing_selected_checksum_line_fails_naming_the_asset() {
    let root = temp_dir("missing-sum");
    let target = host_target();
    let tarball = make_release(&root, "0.1.0", target);
    let release_dir = tarball.parent().unwrap();
    let sums = format!("{}  rig-0.1.0-decoy-target.tar.gz\n", "a".repeat(64));
    std::fs::write(release_dir.join("SHA256SUMS"), sums).expect("write sums without asset");
    let install_dir = root.join("prefix");
    let output = run_install(&root, &install_dir, &[]);
    assert!(!output.status.success(), "missing checksum line must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let asset = format!("rig-0.1.0-{target}.tar.gz");
    assert!(stderr.contains(&asset), "stderr names the asset: {stderr}");
    assert!(
        stderr.to_lowercase().contains("checksum"),
        "stderr names the checksum: {stderr}"
    );
    assert!(!install_dir.join("bin").join("rig").exists(), "no binary installed on failure");
}

#[test]
fn reinstall_updates_harness_and_failed_reinstall_preserves_existing_install() {
    let root = temp_dir("reinstall");
    let target = host_target();
    let install_dir = root.join("prefix");
    let binary = install_dir.join("bin").join("rig");
    let contract = install_dir
        .join("share")
        .join("rig")
        .join("harness")
        .join("contract.md");

    make_release(&root, "0.1.0", target);
    let first = run_install(&root, &install_dir, &[]);
    assert!(
        first.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(installed_version(&binary), "rig 0.1.0");
    assert!(std::fs::read_to_string(&contract).unwrap().contains("Contract 0.1.0"));

    make_release(&root, "0.2.0", target);
    let second = run_install(&root, &install_dir, &[("RIG_VERSION", "0.2.0")]);
    assert!(
        second.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&second.stdout),
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(installed_version(&binary), "rig 0.2.0");
    let updated = std::fs::read_to_string(&contract).expect("contract");
    assert!(updated.contains("Contract 0.2.0"), "harness updated: {updated}");
    assert!(!updated.contains("Contract 0.1.0"), "old harness replaced: {updated}");

    let release_dir = root.join("downloads").join("v0.2.0");
    let bad_sums = format!("{}  rig-0.2.0-{target}.tar.gz\n", "f".repeat(64));
    std::fs::write(release_dir.join("SHA256SUMS"), bad_sums).expect("write bad sums");
    let failed = run_install(&root, &install_dir, &[("RIG_VERSION", "0.2.0")]);
    assert!(!failed.status.success(), "bad checksum reinstall must fail");
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(stderr.to_lowercase().contains("checksum"), "stderr names the checksum: {stderr}");
    assert_eq!(installed_version(&binary), "rig 0.2.0", "existing binary untouched");
    let after_failure = std::fs::read_to_string(&contract).expect("contract still present");
    assert_eq!(after_failure, updated, "existing harness untouched");
}

#[test]
fn metacharacter_install_dir_is_escaped_in_shell_config() {
    let root = temp_dir("metachar");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let bashrc = home.join(".bashrc");
    std::fs::write(&bashrc, "# existing\n").expect("bashrc");
    let install_dir = root.join("pre\"fix$(touch PWNED)");
    let path = "/usr/bin:/bin".to_string();
    let envs = [
        ("SHELL", "/bin/bash"),
        ("PATH", path.as_str()),
        ("RIG_NO_MODIFY_PATH", ""),
    ];
    let output = run_install(&root, &install_dir, &envs);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(install_dir.join("bin").join("rig").is_file(), "binary installed");
    assert!(
        install_dir
            .join("share")
            .join("rig")
            .join("harness")
            .join("contract.md")
            .is_file(),
        "harness installed"
    );
    let text = std::fs::read_to_string(&bashrc).expect("bashrc");
    assert_eq!(text.matches("# rig").count(), 1, "one marker: {text}");
    assert!(
        text.contains("pre\\\"fix\\$(touch PWNED)/bin:$PATH"),
        "shell config escapes metacharacters: {text}"
    );
    let source = Command::new("sh")
        .arg("-c")
        .arg(". \"$HOME/.bashrc\"")
        .current_dir(&root)
        .env("HOME", &home)
        .output()
        .expect("source bashrc");
    assert!(
        source.status.success(),
        "sourcing bashrc failed: {}",
        String::from_utf8_lossy(&source.stderr)
    );
    assert!(!root.join("PWNED").exists(), "shell config executed the command substitution");
}

#[test]
fn already_on_path_prints_message_and_skips_shell_config() {
    let root = temp_dir("already-on-path");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let bashrc = home.join(".bashrc");
    std::fs::write(&bashrc, "# existing\n").expect("bashrc");
    let install_dir = root.join("prefix");
    let bin_dir = install_dir.join("bin");
    let path = format!("/usr/bin:/bin:{}", bin_dir.display());
    let envs = [
        ("SHELL", "/bin/bash"),
        ("PATH", path.as_str()),
        ("RIG_NO_MODIFY_PATH", ""),
    ];
    let output = run_install(&root, &install_dir, &envs);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!("PATH already contains {}", bin_dir.display())),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("export PATH="), "no export line: {stdout}");
    let text = std::fs::read_to_string(&bashrc).expect("bashrc");
    assert_eq!(text, "# existing\n", "config untouched: {text}");
}

#[test]
fn rig_no_modify_path_skips_edit_and_prints_export_line() {
    let root = temp_dir("no-modify-path");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let bashrc = home.join(".bashrc");
    std::fs::write(&bashrc, "# existing\n").expect("bashrc");
    let install_dir = root.join("prefix");
    let path = "/usr/bin:/bin".to_string();
    let envs = [
        ("SHELL", "/bin/bash"),
        ("PATH", path.as_str()),
        ("RIG_NO_MODIFY_PATH", "1"),
    ];
    let output = run_install(&root, &install_dir, &envs);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("add this line to your shell config:"), "stdout: {stdout}");
    let export_line = format!("export PATH=\"{}:$PATH\"", install_dir.join("bin").display());
    assert!(stdout.contains(&export_line), "export line printed: {stdout}");
    let text = std::fs::read_to_string(&bashrc).expect("bashrc");
    assert_eq!(text, "# existing\n", "config untouched: {text}");
}

#[test]
fn install_dir_defaults_to_home_local_when_unset() {
    let root = temp_dir("home-default");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let output = Command::new("sh")
        .arg(repo_root().join("install.sh"))
        .current_dir(&root)
        .env("RIG_VERSION", "0.1.0")
        .env(
            "RIG_DOWNLOAD_BASE",
            format!("file://{}", root.join("downloads").display()),
        )
        .env("RIG_NO_MODIFY_PATH", "1")
        .env("HOME", &home)
        .env_remove("RIG_INSTALL_DIR")
        .output()
        .expect("run install.sh");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = home.join(".local").join("bin").join("rig");
    let contract = home
        .join(".local")
        .join("share")
        .join("rig")
        .join("harness")
        .join("contract.md");
    assert!(binary.is_file(), "binary at default prefix: {}", binary.display());
    assert!(contract.is_file(), "harness at default prefix: {}", contract.display());
    assert_eq!(installed_version(&binary), "rig 0.1.0");
}

#[test]
fn fish_shell_uses_single_quoted_add_path_and_prints_source_next_step() {
    let root = temp_dir("fish");
    let target = host_target();
    make_release(&root, "0.1.0", target);
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let install_dir = root.join("pre'fix");
    let path = "/usr/bin:/bin".to_string();
    let envs = [
        ("SHELL", "/usr/bin/fish"),
        ("PATH", path.as_str()),
        ("RIG_NO_MODIFY_PATH", ""),
    ];
    let output = run_install(&root, &install_dir, &envs);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let config = home.join(".config").join("fish").join("config.fish");
    let text = std::fs::read_to_string(&config).expect("fish config");
    let escaped = install_dir
        .join("bin")
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('\'', "\\'");
    let line = format!("fish_add_path '{escaped}'");
    assert!(text.contains(&line), "fish config: {text}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&format!("source {}", config.display())), "stdout: {stdout}");
}
