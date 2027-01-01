use std::path::Path;

use super::*;

fn refused(command: &str) -> String {
    complex(command).unwrap_or_else(|| panic!("expected complex to refuse {command:?}"))
}

#[test]
fn a_script_like_command_is_refused_with_its_reason() {
    assert!(refused("for i in 1 2 3; do\necho $i\ndone").contains("for control flow"));
    assert!(refused("if [ -f x ]; then\n  echo x\nfi").contains("if control flow"));
    assert!(
        refused("while read line; do\n  echo $line\ndone < file").contains("while control flow")
    );
    assert!(
        refused("echo a; echo b; echo c; echo d; echo e; echo f; echo g; echo h; echo i")
            .contains("chained commands")
    );
    assert!(
        refused("echo a && echo b && echo c && echo d && echo e && echo f && echo g")
            .contains("shell operators")
    );
    assert!(
        refused(
            &(0..13)
                .map(|i| format!("echo {i}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
        .contains("lines of commands")
    );
    assert!(refused(&format!("echo {}", "a".repeat(9 * 1024))).contains("bytes"));
    assert!(refused("cat <<'EOF'\none\ntwo\nthree\nfour\nfive\nEOF").contains("heredoc"));
    assert!(refused("bash -c 'for i in 1 2; do\necho $i\ndone'").contains("interpreter script"));
    assert!(refused("bash -c $'for i in 1 2; do echo $i; done'").contains("interpreter script"));
}

#[test]
fn short_commands_and_quoted_snippets_are_not_refused() {
    for command in [
        "cargo test -p tools",
        "rg -n 'foo|bar' src && sed -n '1,10p' file",
        "awk 'BEGIN { for (i = 0; i < 1000; i++) print i }'",
        "python3 -c 'import sys; print(sys.stdin.isatty())'",
        "for i in $(seq 200); do [ -e x ] && break; sleep 0.05; done",
        "for f in *.jpg; do echo \"--- $f\"; cat $f; done; echo done",
        "cat <<'EOF'\none\ntwo\nEOF",
        "# a comment\necho hi",
    ] {
        assert_eq!(complex(command), None, "refused {command:?}");
    }
}

#[test]
fn destructive_removals_are_named() {
    for (command, reason) in [
        ("rm -rf build", "`rm -rf`"),
        ("rm -r build", "`rm -r`"),
        ("rm -f old.txt", "`rm -f`"),
        ("rm --recursive build", "`rm -r`"),
        ("rm -R build", "`rm -r`"),
        ("find . -name '*.tmp' -delete", "`find -delete`"),
        ("git clean -fd", "`git clean -f`"),
        ("git reset --hard", "`git reset --hard`"),
        ("echo hi && rm -rf build", "`rm -rf`"),
        ("for f in a b; do rm -rf $f; done", "`rm -rf`"),
    ] {
        assert_eq!(dangerous(command).as_deref(), Some(reason), "{command:?}");
    }
}

#[test]
fn ordinary_commands_are_not_dangerous() {
    for command in [
        "rm file.txt",
        "rm -- -rf",
        "cargo build",
        "git status",
        "git clean -n",
        "echo 'rm -rf /'",
        "ls -la",
    ] {
        assert_eq!(dangerous(command), None, "flagged {command:?}");
    }
}

#[test]
fn the_first_delete_is_refused_and_the_exact_repeat_confirms_it() {
    let confirmations = Confirmations::default();
    let dir = Path::new("/work");
    let command = "rm -rf build";
    let first = confirmations
        .check(dir, command, "`rm -rf`")
        .expect_err("the first call is refused");
    assert!(
        first.contains("Refused (dangerous command: `rm -rf`)"),
        "{first}"
    );
    assert!(
        first.contains("Are you sure this command is necessary"),
        "{first}"
    );
    assert!(first.contains("Back up the files"), "{first}");
    assert!(
        first.contains("run the exact same `bash` command again"),
        "{first}"
    );
    assert_eq!(confirmations.check(dir, command, "`rm -rf`"), Ok(()));
    // A different command starts a new check, as does a different directory.
    assert!(confirmations.check(dir, "rm -rf dist", "`rm -rf`").is_err());
    assert!(
        confirmations
            .check(Path::new("/other"), command, "`rm -rf`")
            .is_err()
    );
}

#[test]
fn a_clone_of_the_state_shares_confirmations() {
    // A struct update of `BashTool` clones its confirmation state, as a lane does across turns.
    let confirmations = Confirmations::default();
    let dir = Path::new("/work");
    assert!(
        confirmations
            .check(dir, "rm -rf build", "`rm -rf`")
            .is_err()
    );
    let shared = confirmations.clone();
    drop(confirmations);
    assert_eq!(shared.check(dir, "rm -rf build", "`rm -rf`"), Ok(()));
}

#[test]
fn common_prefixes_and_wrapped_scripts_do_not_hide_deletions() {
    for command in [
        "FOO=1 rm -rf build",
        "/bin/rm -rf build",
        "sudo rm -rf build",
        "command rm -rf build",
        "git -C sub clean -fd",
        "bash -c 'rm -rf build'",
        "sh -c 'git clean -fd'",
        "bash <<'EOF'\nrm -rf build\nEOF",
        "cat <<'EOF' | sh\nrm -rf build\nEOF",
        "echo $((1<<2))\nrm -rf build\necho x",
    ] {
        assert!(dangerous(command).is_some(), "missed {command:?}");
    }
    assert!(dangerous("python3 - <<'EOF'\nimport shutil\nshutil.rmtree('build')\nEOF").is_some());
    assert!(dangerous("python3 -c \"import shutil; shutil.rmtree('build')\"").is_some());
}

#[test]
fn single_line_embedded_scripts_are_refused() {
    for command in [
        "bash -c 'for i in 1 2; do echo $i; done'",
        "bash -c \"for i in 1 2; do echo $i; done\"",
        "echo $((1<<2))\nfor i in 1 2 3; do\necho $i\ndone",
    ] {
        assert!(complex(command).is_some(), "missed {command:?}");
    }
}

#[test]
fn comments_quotes_and_dry_run_flags_are_not_refused() {
    for command in [
        "# note: a; b; c; d; e; f; g",
        "# a\n# b\n# c\n# d\n# e\n# f\n# g\necho hi",
        "echo \"a\\\"; rm -rf build\"",
        "find . -name '-delete'",
        "git reset --soft -- '--hard'",
        "git clean -nf",
        "cat << \"EOF\"\nfor i in 1 2 3; do\necho $i\ndone\nEOF",
        "cat <<\\EOF\nrm -rf /\nEOF",
        "echo 'a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\nm'",
    ] {
        assert_eq!(complex(command), None, "complex refused {command:?}");
        assert_eq!(dangerous(command), None, "dangerous refused {command:?}");
    }
}

#[test]
fn commands_of_only_wrappers_or_assignments_do_not_panic() {
    for command in [
        "FOO=1",
        "sudo",
        "env",
        "!",
        "sudo env FOO=1",
        "python3 - <<'EOF'\nfs=[\"a.py\"]\np=Path(fs[0])\nEOF",
        "bash -c 'FOO=1; sudo'",
        "cat <<'EOF' | sh\nsudo\nEOF",
        "# just a comment\nFOO=1",
    ] {
        let _ = complex(command);
        assert_eq!(dangerous(command), None, "dangerous refused {command:?}");
    }
}
