#[path = "support/fixture_harness.rs"]
mod fixture_harness;
#[path = "support/write_file.rs"]
mod write_file;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use time::{Date, Duration, OffsetDateTime};

use rig::observe::{brief, brief_line, check, list_observations, list_outcome, new_observation, resolve, NewArgs, ResolveArgs};
use fixture_harness::fixture_harness;
use write_file::write_file;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-observe-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let project = temp_dir(name);
    std::fs::create_dir_all(project.join("observations")).unwrap();
    write_file(&project.join("src").join("sample.rs"), "pub fn sample() {}\n");
    let home = fixture_harness(&project);
    (project, home)
}

fn compact_day(day: Date) -> String {
    format!(
        "{:04}{:02}{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

fn iso_day(day: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

fn write_observation(project: &Path, day: Date, slug: &str, status: &str) {
    let name = format!("{}T000000Z-{slug}.md", compact_day(day));
    let text = format!(
        "+++\nversion = 1\ntitle = \"{slug}\"\ndate = {}\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"{status}\"\n+++\n\nBody text.\n",
        iso_day(day)
    );
    write_file(&project.join("observations").join(name), &text);
}

fn git(project: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .arg("-C")
        .arg(project)
        .arg("-c")
        .arg("commit.gpgsign=false")
        .args(args)
        .output()
        .expect("git")
}

fn new_args(title: &str, target: &str) -> NewArgs {
    NewArgs {
        title: title.to_string(),
        targets: vec![target.to_string()],
        kind: "gap".to_string(),
        task: Some("TASK-1".to_string()),
        session: None,
        commit: None,
        local: false,
        body: "Something observed that needs a fix.\n".to_string(),
    }
}

#[test]
fn new_list_check_and_validate_targets() {
    let (project, home) = setup("new");
    let path = new_observation(&project, &home, &new_args("Fix the gap", "skill:foo")).expect("create");
    assert!(path.starts_with(project.join("observations")));
    assert!(path.parent().unwrap() == project.join("observations"));
    assert!(path.file_name().unwrap().to_string_lossy().ends_with("-fix-the-gap.md"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("+++\n"), "TOML header opens with +++");
    assert!(text.contains("version = 1"), "header carries the format version: {text}");
    assert!(text.contains("title = \"Fix the gap\""));
    assert!(text.contains("kind = \"gap\""));
    assert!(text.contains("status = \"open\""));
    assert!(text.contains("\"skill:foo\""));

    let rows = list_observations(&project, true, None).expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Fix the gap");
    assert!(rows[0].targets.contains("skill:foo"));

    let summary = check(&project, &home).expect("check");
    assert_eq!(summary.files, 1);
    assert!(summary.problems.is_empty(), "problems: {:?}", summary.problems);

    for (target, needle) in [
        ("skill:missing", "resolve"),
        ("skill:../x", "lowercase"),
        ("prompt:foo", "target type"),
        ("contract:rig-contract", ""),
        ("contract:nope", "heading"),
        ("tool:sample", ""),
        ("tool:../x", "lowercase"),
        ("agent:implementer", ""),
        ("agent:ghost", "resolve"),
        ("playbook:workflow", ""),
        ("playbook:ghost", "resolve"),
    ] {
        let args = new_args(&format!("Target {}", target.replace([':', '/'], "-")), target);
        let result = new_observation(&project, &home, &args);
        if needle.is_empty() {
            assert!(result.is_ok(), "target {target} should validate, got {:?}", result.err());
        } else {
            let err = result.expect_err("target must be rejected").to_string();
            assert!(err.to_lowercase().contains(needle), "target {target} error {err:?} should mention {needle:?}");
        }
    }

    let mut bad_kind = new_args("Bad kind", "skill:foo");
    bad_kind.kind = "observation".to_string();
    assert!(new_observation(&project, &home, &bad_kind).is_err());
    let mut empty_body = new_args("Empty body", "skill:foo");
    empty_body.body = "  \n".to_string();
    assert!(new_observation(&project, &home, &empty_body).is_err());
}

#[test]
fn local_store_is_untracked_and_git_tracking_is_reported() {
    let (project, home) = setup("local");
    let mut args = new_args("Local note", "skill:foo");
    args.local = true;
    let path = new_observation(&project, &home, &args).expect("local observation");
    assert!(path.starts_with(project.join("observations").join("local")));

    for command in [
        vec!["init", "-q"],
        vec!["config", "user.email", "test@example.com"],
        vec!["config", "user.name", "Test"],
    ] {
        let output = git(&project, &command);
        assert!(output.status.success(), "git {:?} failed: {}", command, String::from_utf8_lossy(&output.stderr));
    }
    let summary = check(&project, &home).expect("check before add");
    assert!(summary.problems.is_empty(), "untracked local entry is clean: {:?}", summary.problems);

    for command in [
        vec!["add", "-f", "observations/local"],
        vec!["commit", "-q", "-m", "track local note"],
    ] {
        let output = git(&project, &command);
        assert!(output.status.success(), "git {:?} failed: {}", command, String::from_utf8_lossy(&output.stderr));
    }
    let summary = check(&project, &home).expect("check");
    assert!(!summary.problems.is_empty(), "tracked local entry is reported");
    assert!(summary.problems.join(" ").contains("observations/local"), "{:?}", summary.problems);
}

#[test]
fn large_tracked_listing_does_not_stall_the_git_check() {
    let (project, home) = setup("large-tracked");
    for command in [
        vec!["init", "-q"],
        vec!["config", "user.email", "test@example.com"],
        vec!["config", "user.name", "Test"],
    ] {
        let output = git(&project, &command);
        assert!(output.status.success(), "git {:?} failed: {}", command, String::from_utf8_lossy(&output.stderr));
    }
    let bulk = project.join("bulk");
    let filler = "x".repeat(60);
    for index in 0..1100 {
        write_file(&bulk.join(format!("{index:04}-{filler}.txt")), "");
    }
    let output = git(&project, &["add", "bulk"]);
    assert!(output.status.success(), "git add failed: {}", String::from_utf8_lossy(&output.stderr));
    let mut args = new_args("Local note", "skill:foo");
    args.local = true;
    new_observation(&project, &home, &args).expect("local observation");
    let started = Instant::now();
    let summary = check(&project, &home).expect("check");
    assert!(summary.problems.is_empty(), "{:?}", summary.problems);
    assert!(started.elapsed().as_secs() < 10, "git listing stalled");
}

#[test]
fn brief_counts_and_due_threshold() {
    let (project, home) = setup("brief");
    new_observation(&project, &home, &new_args("Open one", "skill:foo")).expect("open");
    let summary = brief(&project).expect("brief");
    assert_eq!(summary.open, 1);
    assert_eq!(summary.parked, 0);
    assert_eq!(summary.unreadable, 0);
    assert!(!summary.due);
    assert!(brief_line(&summary).contains("1 open"));
    assert!(brief_line(&summary).contains("review due: no"));

    let resolved = resolve(
        &project,
        &home,
        &ResolveArgs {
            key: "open-one".to_string(),
            status: "done".to_string(),
            note: Some("fixed".to_string()),
            commit: Some("abc123".to_string()),
            until: None,
            archive: false,
        },
    )
    .expect("resolve done");
    let text = std::fs::read_to_string(&resolved).unwrap();
    assert!(text.contains("status = \"done\""));
    assert!(text.contains("resolution = \"fixed (commit abc123)\""));
    assert!(text.contains("resolved = "));

    let old = project.join("observations").join("20200101T000000Z-old-open.md");
    write_file(
        &old,
        "+++\ntitle = \"Old open\"\ndate = 2020-01-01\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"open\"\nversion = 1\n+++\n\nBody text.\n",
    );
    let summary = brief(&project).expect("brief with old open");
    assert_eq!(summary.open, 1);
    assert!(summary.due, "an entry older than 14 days makes review due");
    assert!(summary.oldest_age_days.unwrap_or(0) >= 14);
    assert!(brief_line(&summary).contains("review due: yes"));

    write_file(&project.join("observations").join("broken.md"), "no header here\n");
    let summary = brief(&project).expect("brief with unreadable");
    assert_eq!(summary.unreadable, 1);
    let report = check(&project, &home).expect("check");
    assert!(report.problems.join(" ").contains("broken.md"));
}

#[test]
fn resolve_rules_and_archive_destinations() {
    let (project, home) = setup("resolve");
    let tracked = new_observation(&project, &home, &new_args("Archive me", "skill:foo")).expect("new");
    let key = tracked.file_stem().unwrap().to_string_lossy().to_string();

    let err = resolve(&project, &home, &ResolveArgs { key: key.clone(), status: "parked".to_string(), note: None, commit: None, until: None, archive: false }).expect_err("parked needs until");
    assert!(err.to_string().contains("--until"), "{err}");
    resolve(&project, &home, &ResolveArgs { key: key.clone(), status: "parked".to_string(), note: None, commit: None, until: Some("2026-02-01".to_string()), archive: false }).expect("park");
    resolve(&project, &home, &ResolveArgs { key: key.clone(), status: "open".to_string(), note: None, commit: None, until: None, archive: false }).expect("reopen parked");

    let archived = resolve(
        &project,
        &home,
        &ResolveArgs {
            key: key.clone(),
            status: "declined".to_string(),
            note: Some("not a gap".to_string()),
            commit: None,
            until: None,
            archive: true,
        },
    )
    .expect("archive declined");
    assert_eq!(archived.parent().unwrap(), project.join("observations").join("archive"));
    assert!(!tracked.exists(), "archived file leaves observations/");
    assert!(archived.exists());

    let mut local_args = new_args("Local archive", "skill:foo");
    local_args.local = true;
    let local = new_observation(&project, &home, &local_args).expect("local");
    let local_key = local.file_stem().unwrap().to_string_lossy().to_string();
    let local_archived = resolve(
        &project,
        &home,
        &ResolveArgs {
            key: local_key,
            status: "done".to_string(),
            note: Some("handled".to_string()),
            commit: None,
            until: None,
            archive: true,
        },
    )
    .expect("archive local");
    assert_eq!(local_archived.parent().unwrap(), project.join("observations").join("local").join("archive"));
    let err = resolve(&project, &home, &ResolveArgs { key: "missing-key".to_string(), status: "done".to_string(), note: Some("x".to_string()), commit: None, until: None, archive: false }).expect_err("no match");
    assert!(err.to_string().contains("no observation"));
}

#[test]
fn version_header_is_required_and_reported() {
    let (project, home) = setup("version");
    let base = project.join("observations");
    write_file(
        &base.join("20200101T000000Z-no-version.md"),
        "+++\ntitle = \"No version\"\ndate = 2020-01-01\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"open\"\n+++\n\nBody.\n",
    );
    write_file(
        &base.join("20200102T000000Z-bad-version.md"),
        "+++\nversion = 2\ntitle = \"Bad version\"\ndate = 2020-01-02\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"open\"\n+++\n\nBody.\n",
    );
    let summary = check(&project, &home).expect("check");
    assert_eq!(summary.files, 2);
    assert!(
        summary.problems.iter().any(|problem| problem.contains("no-version.md") && problem.contains("version")),
        "missing version is a problem naming the path and version: {:?}",
        summary.problems
    );
    assert!(
        summary.problems.iter().any(|problem| problem.contains("bad-version.md") && problem.contains("version")),
        "wrong version is a problem naming the path and version: {:?}",
        summary.problems
    );
    let err = list_observations(&project, false, None)
        .expect_err("list rejects a header without version 1")
        .to_string();
    assert!(err.contains("version"), "{err}");
    let summary = brief(&project).expect("brief");
    assert_eq!(summary.unreadable, 2);
    assert!(summary.scan_broken);
}

#[test]
fn ten_open_observations_make_review_due() {
    let (project, home) = setup("due-ten");
    for index in 0..10 {
        new_observation(&project, &home, &new_args(&format!("Entry {index}"), "skill:foo")).expect("new");
    }
    let summary = brief(&project).expect("brief");
    assert_eq!(summary.open, 10);
    assert_eq!(summary.unreadable, 0);
    assert!(summary.due, "the tenth open entry makes review due");
    assert!(summary.oldest_age_days.unwrap_or(-1) >= 0);
}

#[test]
fn missing_tool_target_does_not_write_a_file() {
    let (project, home) = setup("target-tool");
    let err = new_observation(&project, &home, &new_args("Ghost tool", "tool:ghost"))
        .expect_err("missing tool file")
        .to_string();
    assert!(err.contains("resolve"), "{err}");
    assert!(err.contains("tool:ghost"), "{err}");
    let rows = list_observations(&project, false, None).expect("list");
    assert!(rows.is_empty());
}

#[test]
fn resolve_rejects_invalid_transitions_and_ambiguous_keys() {
    let (project, home) = setup("resolve-rules");
    let path = new_observation(&project, &home, &new_args("Rule target", "skill:foo")).expect("new");
    let key = path.file_stem().unwrap().to_string_lossy().to_string();
    let args = |status: &str, note: Option<&str>, until: Option<&str>, archive: bool| ResolveArgs {
        key: key.clone(),
        status: status.to_string(),
        note: note.map(str::to_string),
        commit: None,
        until: until.map(str::to_string),
        archive,
    };
    let err = resolve(&project, &home, &args("open", None, None, false))
        .expect_err("an open observation does not reopen")
        .to_string();
    assert!(err.contains("parked"), "{err}");
    let err = resolve(&project, &home, &args("done", None, None, false))
        .expect_err("closing needs a note")
        .to_string();
    assert!(err.contains("--note"), "{err}");
    let err = resolve(&project, &home, &args("done", Some("ok"), Some("2026-02-01"), false))
        .expect_err("closing rejects until")
        .to_string();
    assert!(err.contains("--until"), "{err}");
    let err = resolve(&project, &home, &args("parked", None, Some("2026-02-01"), true))
        .expect_err("parking rejects archive")
        .to_string();
    assert!(err.contains("--archive"), "{err}");
    let err = resolve(&project, &home, &args("parked", Some("x"), Some("2026-02-01"), false))
        .expect_err("parking rejects a note")
        .to_string();
    assert!(err.contains("--note"), "{err}");
    assert!(path.is_file(), "failed resolves leave the observation in place");

    let destination = project.join("observations").join("archive").join(path.file_name().unwrap());
    write_file(&destination, "existing\n");
    let err = resolve(&project, &home, &args("declined", Some("no"), None, true))
        .expect_err("existing archive destination")
        .to_string();
    assert!(err.contains("already exists"), "{err}");
    assert!(path.is_file(), "an archive collision leaves the original in place");

    new_observation(&project, &home, &new_args("Second target", "skill:foo")).expect("second");
    let err = resolve(
        &project,
        &home,
        &ResolveArgs {
            key: "observations/".to_string(),
            status: "done".to_string(),
            note: Some("x".to_string()),
            commit: None,
            until: None,
            archive: false,
        },
    )
    .expect_err("relative prefix matches both observations")
    .to_string();
    assert!(err.contains("more than one"), "{err}");
    assert!(err.contains("observations/"), "{err}");
}

#[test]
fn due_threshold_uses_thirteen_clean_days_and_fourteen_due_days() {
    let (project, _home) = setup("due-days");
    let today = OffsetDateTime::now_utc().date();

    write_observation(&project, today - Duration::days(13), "thirteen-days", "open");
    let summary = brief(&project).expect("brief at 13 days");
    if OffsetDateTime::now_utc().date() != today {
        return;
    }
    assert_eq!(summary.open, 1);
    assert_eq!(summary.parked, 0);
    assert_eq!(summary.unreadable, 0);
    assert_eq!(summary.oldest_age_days, Some(13));
    assert!(!summary.due, "13 days old stays below the 14-day threshold");

    write_observation(&project, today - Duration::days(14), "fourteen-days", "open");
    let summary = brief(&project).expect("brief at 14 days");
    if OffsetDateTime::now_utc().date() != today {
        return;
    }
    assert_eq!(summary.open, 2);
    assert_eq!(summary.oldest_age_days, Some(14));
    assert!(summary.due, "14 days old makes review due");
}

#[test]
fn nine_open_entries_are_not_due_and_ten_are_due() {
    let (project, home) = setup("due-count-boundary");
    for index in 0..9 {
        new_observation(&project, &home, &new_args(&format!("Entry {index}"), "skill:foo")).expect("new");
    }
    let summary = brief(&project).expect("brief with nine open");
    assert_eq!(summary.open, 9);
    assert_eq!(summary.unreadable, 0);
    assert_eq!(summary.oldest_age_days, Some(0));
    assert!(!summary.due, "nine open entries stay below the 10-entry threshold");

    new_observation(&project, &home, &new_args("Entry nine", "skill:foo")).expect("tenth open");
    let summary = brief(&project).expect("brief with ten open");
    assert_eq!(summary.open, 10);
    assert!(summary.due, "the tenth open entry makes review due");
}

#[test]
fn list_outcome_reports_broken_file_without_hiding_valid_rows() {
    let (project, home) = setup("list-outcome");
    let valid = new_observation(&project, &home, &new_args("Valid one", "skill:foo")).expect("valid");
    let broken = project.join("observations").join("broken-entry.md");
    write_file(&broken, "not an observation\n");

    let outcome = list_outcome(&project, false, None).expect("list outcome");
    assert_eq!(outcome.files, 2);
    assert_eq!(outcome.readable, 1);
    assert_eq!(outcome.rows.len(), 1);
    assert_eq!(outcome.rows[0].title, "Valid one");
    assert_eq!(outcome.errors.len(), 1);
    assert!(
        outcome.errors[0].contains("observations/broken-entry.md"),
        "error names the broken path: {:?}",
        outcome.errors
    );
    assert!(valid.is_file());

    let err = list_observations(&project, false, None)
        .expect_err("list_observations still fails on a broken file")
        .to_string();
    assert!(err.contains("broken-entry.md"), "{err}");
}

#[test]
fn brief_reports_bad_status_or_date_as_errors_not_a_broken_scan() {
    let (project, _home) = setup("brief-errors");
    let today = OffsetDateTime::now_utc().date();
    write_observation(&project, today, "good-open", "open");
    write_observation(&project, today, "bad-status", "unknown");
    let bad_date = format!("{}T000000Z-bad-date.md", compact_day(today));
    write_file(
        &project.join("observations").join(bad_date),
        "+++\nversion = 1\ntitle = \"Bad date\"\ndate = \"not-a-date\"\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"open\"\n+++\n\nBody.\n",
    );

    let summary = brief(&project).expect("brief");
    assert_eq!(summary.open, 1);
    assert!(summary.unreadable >= 1, "errors: {:?}", summary.errors);
    assert_eq!(summary.unreadable, 2);
    assert_eq!(summary.errors.len(), 2);
    assert!(!summary.scan_broken, "header-valid entries keep the scan readable");
    assert!(
        summary
            .errors
            .iter()
            .any(|error| error.contains("observations/") && error.contains("bad-status.md")),
        "{:?}",
        summary.errors
    );
    assert!(
        summary
            .errors
            .iter()
            .any(|error| error.contains("observations/") && error.contains("bad-date.md")),
        "{:?}",
        summary.errors
    );
}

#[test]
fn brief_marks_scan_broken_when_only_broken_files_exist() {
    let (project, _home) = setup("brief-broken");
    write_file(&project.join("observations").join("broken-only.md"), "no header here\n");
    let summary = brief(&project).expect("brief");
    assert_eq!(summary.unreadable, 1);
    assert_eq!(summary.errors.len(), 1);
    assert!(summary.scan_broken, "no readable entries means the scan is broken");
    assert!(
        summary.errors[0].contains("observations/broken-only.md"),
        "{:?}",
        summary.errors
    );
}

#[test]
fn non_utf8_contract_fails_naming_the_contract_path() {
    let (project, home) = setup("contract-utf8");
    let created = new_observation(&project, &home, &new_args("Contract target", "contract:rig-contract"))
        .expect("valid contract target before corruption");
    let key = created.file_stem().unwrap().to_string_lossy().to_string();
    let contract = home.join("contract.md");
    let bytes: [u8; 3] = [0xff, 0xfe, 0xfd];
    std::fs::write(&contract, bytes).expect("write non-utf8 contract");

    let err = new_observation(&project, &home, &new_args("Second contract target", "contract:rig-contract"))
        .expect_err("unreadable contract must fail")
        .to_string();
    assert!(err.contains("cannot read"), "{err}");
    assert!(err.contains(&contract.display().to_string()), "{err}");
    assert!(!err.contains("is not a heading"), "{err}");

    let err = resolve(
        &project,
        &home,
        &ResolveArgs {
            key,
            status: "parked".to_string(),
            note: None,
            commit: None,
            until: Some("2026-02-01".to_string()),
            archive: false,
        },
    )
    .expect_err("resolve propagates the contract read failure")
    .to_string();
    assert!(err.contains(&contract.display().to_string()), "{err}");

    let summary = check(&project, &home).expect("check");
    assert!(
        summary
            .problems
            .iter()
            .any(|problem| problem.contains(&contract.display().to_string())),
        "check reports the contract read failure: {:?}",
        summary.problems
    );
}
