use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand};

use crate::error::{RigError, Result};
use crate::harness;
use crate::interactive;
use crate::observe;
use crate::roles;
use crate::workflow::{self, MarkRecord, MarkRequest};

#[derive(Parser, Debug)]
#[command(
    name = "rig",
    version,
    about = "Native agent harness for contract-driven coding tasks",
    after_help = "Without a command, rig starts an interactive session in a terminal and runs one task from piped stdin; `rig chat` starts the session explicitly."
)]
struct Cli {
    #[arg(long, global = true)]
    cwd: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    #[command(about = "Run one task")]
    Run(RunCmd),
    #[command(about = "Run a role")]
    Role(RoleCmd),
    #[command(about = "Start an interactive session")]
    Chat(ChatCmd),
    #[command(about = "Record a workflow mark")]
    Mark(MarkCmd),
    #[command(about = "Print the next workflow step")]
    Next(NextCmd),
    #[command(about = "Show a task's mark graph")]
    Graph(GraphCmd),
    #[command(about = "Validate a task plan")]
    CheckPlan { task_id: String },
    #[command(about = "Inspect the ledger")]
    Ledger {
        #[command(subcommand)]
        command: LedgerCommand,
    },
    #[command(about = "Read or resolve observations")]
    Observe {
        #[command(subcommand)]
        command: ObserveCommand,
    },
    #[command(about = "Show version, harness home, ledger, and model config")]
    Info,
}

#[derive(Subcommand, Debug)]
enum LedgerCommand {
    Check,
}

#[derive(Subcommand, Debug)]
enum ObserveCommand {
    New(ObserveNewArgs),
    List(ObserveListArgs),
    Brief,
    Check,
    Resolve(ObserveResolveArgs),
}

#[derive(Args, Debug, Clone, Default)]
struct RunOptions {
    #[arg(long)]
    model: Option<String>,
    #[arg(long)]
    api_base: Option<String>,
    #[arg(long)]
    api_key_file: Option<PathBuf>,
    #[arg(long)]
    max_steps: Option<u32>,
    #[arg(long = "time-limit")]
    time_limit_secs: Option<u64>,
    #[arg(long = "cost-limit")]
    cost_limit_usd: Option<f64>,
    #[arg(long)]
    output: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct RunCmd {
    #[arg(long)]
    task: String,
    #[arg(long)]
    task_id: Option<String>,
    #[command(flatten)]
    options: RunOptions,
}

#[derive(Args, Debug)]
struct ChatCmd {
    #[command(flatten)]
    options: RunOptions,
}

#[derive(Args, Debug)]
struct RoleCmd {
    name: String,
    #[arg(long)]
    brief: String,
    #[arg(long)]
    out: Option<PathBuf>,
    #[arg(long)]
    task_id: Option<String>,
    #[arg(long)]
    model: Option<String>,
    #[arg(long)]
    api_base: Option<String>,
    #[arg(long)]
    api_key_file: Option<PathBuf>,
    #[arg(long)]
    max_turns: Option<u32>,
    #[arg(long = "time-limit")]
    time_limit_secs: Option<u64>,
    #[arg(long = "cost-limit")]
    cost_limit_usd: Option<f64>,
    #[arg(long)]
    output: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct MarkCmd {
    phase: String,
    #[arg(long)]
    task: String,
    #[arg(long)]
    status: Option<String>,
    #[arg(long)]
    note: Option<String>,
    #[arg(long)]
    skip: Option<String>,
    #[arg(long)]
    lock_scope: bool,
    #[arg(long)]
    resume: bool,
    #[arg(long)]
    terminal: bool,
}

#[derive(Args, Debug)]
struct NextCmd {
    #[arg(long)]
    task: String,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct GraphCmd {
    #[arg(long)]
    task: String,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct ObserveNewArgs {
    #[arg(long)]
    kind: String,
    #[arg(long)]
    title: String,
    #[arg(long = "target", required = true, num_args = 1..)]
    targets: Vec<String>,
    #[arg(long)]
    task: Option<String>,
    #[arg(long)]
    session: Option<String>,
    #[arg(long)]
    commit: Option<String>,
    #[arg(long)]
    local: bool,
    #[arg(long)]
    body_file: Option<String>,
}

#[derive(Args, Debug)]
struct ObserveListArgs {
    #[arg(long)]
    open: bool,
    #[arg(long)]
    target: Option<String>,
}

#[derive(Args, Debug)]
struct ObserveResolveArgs {
    key: String,
    #[arg(long)]
    status: String,
    #[arg(long)]
    note: Option<String>,
    #[arg(long)]
    commit: Option<String>,
    #[arg(long)]
    until: Option<String>,
    #[arg(long)]
    archive: bool,
}

pub fn run() -> i32 {
    let cli = Cli::parse();
    let cwd = match cli.cwd {
        Some(path) => path,
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(error) => {
                eprintln!("rig: {}", RigError::io("cannot determine current directory", error));
                return 1;
            }
        },
    };
    let result = match cli.command {
        Some(command) => dispatch(command, &cwd),
        None => bare_command(&cwd),
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("rig: {error}");
            error.exit_code()
        }
    }
}

fn bare_command(cwd: &Path) -> Result<i32> {
    if std::io::stdin().is_terminal() {
        let mut args = run_args_from_options(RunOptions::default(), String::new(), None);
        args.cwd = Some(cwd.to_path_buf());
        interactive::run_repl(args)
    } else {
        let stdin = read_stdin()?;
        let trimmed = stdin.trim();
        if trimmed.is_empty() {
            return Err(RigError::Config(
                "no task on stdin; pass one with `rig run --task <text>` or run `rig` in a terminal".into(),
            ));
        }
        run_command(
            RunCmd {
                task: trimmed.to_string(),
                task_id: None,
                options: RunOptions::default(),
            },
            cwd,
        )
    }
}

fn run_args_from_options(
    options: RunOptions,
    task: String,
    task_id: Option<String>,
) -> roles::RunArgs {
    roles::RunArgs {
        task,
        task_id,
        cwd: None,
        model: options.model,
        api_base: options.api_base,
        api_key_file: options.api_key_file,
        max_steps: options.max_steps,
        time_limit_secs: options.time_limit_secs,
        cost_limit_usd: options.cost_limit_usd,
        output: options.output,
    }
}

fn dispatch(command: Command, cwd: &Path) -> Result<i32> {
    match command {
        Command::Run(cmd) => run_command(cmd, cwd),
        Command::Role(cmd) => role_command(cmd, cwd),
        Command::Chat(cmd) => chat_command(cmd, cwd),
        Command::Mark(cmd) => mark_command(cmd, cwd),
        Command::Next(cmd) => next_command(cmd, cwd),
        Command::Graph(cmd) => graph_command(cmd, cwd),
        Command::CheckPlan { task_id } => check_plan_command(&task_id, cwd),
        Command::Ledger { command } => match command {
            LedgerCommand::Check => ledger_check_command(cwd),
        },
        Command::Observe { command } => observe_command(command, cwd),
        Command::Info => info_command(cwd),
    }
}

fn task_marks(cwd: &Path, task_id: &str) -> Result<Vec<MarkRecord>> {
    let records = workflow::read_ledger(&workflow::ledger_path(cwd))?;
    Ok(records
        .into_iter()
        .filter(|record| record.task == task_id)
        .collect())
}

fn run_command(cmd: RunCmd, cwd: &Path) -> Result<i32> {
    let mut args = run_args_from_options(cmd.options, cmd.task, cmd.task_id);
    args.cwd = Some(cwd.to_path_buf());
    let outcome = roles::run_main(args)?;
    interactive::print_outcome(
        &outcome.exit_status,
        &outcome.submission,
        outcome.steps,
        outcome.cost_usd,
        outcome.prompt_tokens,
        outcome.cached_tokens,
        outcome.trajectory_path.as_deref().map(Path::new),
    );
    Ok(if outcome.exit_status == "Submitted" { 0 } else { 1 })
}

fn chat_command(cmd: ChatCmd, cwd: &Path) -> Result<i32> {
    let mut args = run_args_from_options(cmd.options, String::new(), None);
    args.cwd = Some(cwd.to_path_buf());
    interactive::run_repl(args)
}

fn role_command(cmd: RoleCmd, cwd: &Path) -> Result<i32> {
    let report = roles::run_role(roles::RoleArgs {
        role: cmd.name,
        brief: cmd.brief,
        cwd: Some(cwd.to_path_buf()),
        out: cmd.out,
        task_id: cmd.task_id,
        model: cmd.model,
        api_base: cmd.api_base,
        api_key_file: cmd.api_key_file,
        max_turns: cmd.max_turns,
        time_limit_secs: cmd.time_limit_secs,
        cost_limit_usd: cmd.cost_limit_usd,
        output: cmd.output,
    })?;
    println!("role: {}", report.role);
    println!("exit: {}", report.exit_status);
    println!("steps: {}", report.steps);
    println!("cost_usd: {:.6}", report.cost_usd);
    interactive::print_cache_hit(report.prompt_tokens, report.cached_tokens);
    if let Some(path) = &report.trajectory {
        println!("trajectory: {path}");
    }
    Ok(if report.exit_status == "Submitted" { 0 } else { 1 })
}

fn mark_command(cmd: MarkCmd, cwd: &Path) -> Result<i32> {
    let record = workflow::mark(
        cwd,
        &MarkRequest {
            task: cmd.task,
            phase: cmd.phase,
            status: cmd.status,
            note: cmd.note,
            skip: cmd.skip,
            lock_scope: cmd.lock_scope,
            resume: cmd.resume,
            terminal: cmd.terminal,
        },
    )?;
    let line = serde_json::to_string(&record)
        .map_err(|error| RigError::json("serialize mark record", error))?;
    println!("{line}");
    Ok(0)
}

fn next_command(cmd: NextCmd, cwd: &Path) -> Result<i32> {
    let task_id = cmd.task.trim().to_string();
    let (_path, task_text) = workflow::load_task_file(cwd, &task_id)?;
    let mut marks = task_marks(cwd, &task_id)?;
    workflow::sort_task_marks(&mut marks);
    let terminal_stop = marks.last().is_some_and(|mark| {
        mark.phase == "stop" && mark.terminal == Some(true)
    });
    if workflow::scope_locked(&marks) && !terminal_stop {
        workflow::verify_task_scope(&task_id, &task_text, &marks)?;
    }
    let payload = workflow::next_state(&marks, &task_id)?;
    if payload.state == "next" && (payload.step == 1 || payload.step == 2) {
        let problems = workflow::check_plan(&task_id, &task_text);
        if !problems.is_empty() {
            eprintln!("{task_id}: plan gate fails; fix the plan and rerun check-plan {task_id}");
            for problem in &problems {
                eprintln!("{problem}");
            }
            return Ok(1);
        }
    }
    if cmd.json {
        let line = serde_json::to_string(&payload)
            .map_err(|error| RigError::json("serialize next payload", error))?;
        println!("{line}");
    } else {
        match payload.state.as_str() {
            "next" => {
                let mut line = format!("{task_id}: next step {} {}", payload.step, payload.title);
                if payload.failed && payload.scoped == Some(true) {
                    if let Some(count) = payload.corrections {
                        line.push_str(&format!(
                            "; global corrections {count}/{} used",
                            workflow::MAX_CORRECTIONS
                        ));
                    }
                    line.push_str(&format!(
                        "; record: rig mark {} --task {task_id}",
                        payload.phase
                    ));
                } else {
                    if let Some(mark) = &payload.mark {
                        line.push_str(&format!("; record: rig mark {mark} --task {task_id}"));
                    }
                    if !payload.branches.is_empty() {
                        line.push_str(&format!("; branches: {}", payload.branches.join(", ")));
                    }
                }
                println!("{line}");
            }
            "done" => println!("{task_id}: done at step {} (commit marked).", payload.step),
            "stopped" => {
                let mut line = format!("{task_id}: stopped; {}", payload.reason);
                if let Some(resume) = &payload.resume {
                    line.push_str(&format!(
                        "; explicit owner resume: rig mark {resume} --task {task_id} --resume --note 'Owner resume: <reason>'"
                    ));
                } else if payload.scoped == Some(true) {
                    line.push_str("; automatic resume is disabled");
                } else if let Some(mark) = &payload.mark {
                    line.push_str(&format!("; resume: rig mark {mark} --task {task_id}"));
                }
                if !payload.note.is_empty() {
                    line.push_str(&format!("; note: {}", payload.note));
                }
                println!("{line}");
            }
            other => {
                return Err(RigError::Workflow(format!(
                    "unknown next state {other:?}; run `rig next --task {task_id} --json` to inspect"
                )))
            }
        }
    }
    Ok(0)
}

fn graph_command(cmd: GraphCmd, cwd: &Path) -> Result<i32> {
    let task_id = cmd.task.trim().to_string();
    let marks = task_marks(cwd, &task_id)?;
    if cmd.json {
        let payload = workflow::graph_payload(&marks, &task_id);
        let line = serde_json::to_string(&payload)
            .map_err(|error| RigError::json("serialize graph payload", error))?;
        println!("{line}");
    } else {
        println!("{}", workflow::graph_mermaid(&marks, &task_id));
    }
    Ok(0)
}

fn check_plan_command(task_id: &str, cwd: &Path) -> Result<i32> {
    let task_id = task_id.trim();
    // load_task_file rejects a task id outside TASK-N before reading any task file.
    let (_path, task_text) = workflow::load_task_file(cwd, task_id)?;
    let problems = workflow::check_plan(task_id, &task_text);
    if problems.is_empty() {
        println!("{task_id}: plan gate passes");
        Ok(0)
    } else {
        for problem in &problems {
            eprintln!("{problem}");
        }
        Ok(1)
    }
}

fn ledger_check_command(cwd: &Path) -> Result<i32> {
    let path = workflow::ledger_path(cwd);
    let check = workflow::check_ledger(&path)?;
    if check.problems.is_empty() {
        println!("ledger ok: {} records at {}", check.records, path.display());
        Ok(0)
    } else {
        for problem in &check.problems {
            eprintln!("{problem}");
        }
        Ok(1)
    }
}

fn read_stdin() -> Result<String> {
    std::io::read_to_string(std::io::stdin())
        .map_err(|error| RigError::io("cannot read stdin", error))
}

fn read_body(file: Option<&str>) -> Result<String> {
    match file {
        Some(path) if path != "-" => std::fs::read_to_string(path)
            .map_err(|error| RigError::io(format!("cannot read body file {path}"), error)),
        _ => read_stdin(),
    }
}

fn relative_to_cwd(cwd: &Path, path: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(relative) => relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.display().to_string(),
    }
}

fn observe_command(command: ObserveCommand, cwd: &Path) -> Result<i32> {
    let home = harness::resolve_home_from_env()?;
    match command {
        ObserveCommand::New(cmd) => {
            let body = read_body(cmd.body_file.as_deref())?;
            let path = observe::new_observation(
                cwd,
                &home,
                &observe::NewArgs {
                    title: cmd.title,
                    targets: cmd.targets,
                    kind: cmd.kind,
                    task: cmd.task,
                    session: cmd.session,
                    commit: cmd.commit,
                    local: cmd.local,
                    body,
                },
            )?;
            println!("{}", relative_to_cwd(cwd, &path));
            Ok(0)
        }
        ObserveCommand::List(cmd) => {
            let outcome = observe::list_outcome(cwd, cmd.open, cmd.target.as_deref())?;
            for row in &outcome.rows {
                println!(
                    "{} {} {} {} ({})",
                    row.status, row.date, row.targets, row.title, row.path
                );
            }
            for error in &outcome.errors {
                eprintln!("{error}");
            }
            if outcome.errors.is_empty() {
                Ok(0)
            } else if outcome.readable == 0 && outcome.files > 0 {
                Ok(2)
            } else {
                Ok(1)
            }
        }
        ObserveCommand::Brief => {
            let brief = observe::brief(cwd)?;
            println!("{}", observe::brief_line(&brief));
            for error in &brief.errors {
                eprintln!("{error}");
            }
            Ok(if brief.scan_broken {
                2
            } else if brief.unreadable > 0 {
                1
            } else {
                0
            })
        }
        ObserveCommand::Check => {
            let summary = observe::check(cwd, &home)?;
            if summary.problems.is_empty() {
                println!("observations ok: {} files", summary.files);
                Ok(0)
            } else {
                for problem in &summary.problems {
                    eprintln!("{problem}");
                }
                Ok(1)
            }
        }
        ObserveCommand::Resolve(cmd) => {
            let path = observe::resolve(
                cwd,
                &home,
                &observe::ResolveArgs {
                    key: cmd.key,
                    status: cmd.status,
                    note: cmd.note,
                    commit: cmd.commit,
                    until: cmd.until,
                    archive: cmd.archive,
                },
            )?;
            println!("{}", relative_to_cwd(cwd, &path));
            Ok(0)
        }
    }
}

fn info_command(cwd: &Path) -> Result<i32> {
    let home = harness::resolve_home_from_env()?;
    let ledger = workflow::ledger_path(cwd);
    let model = std::env::var("RIG_MODEL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    println!("rig {}", env!("CARGO_PKG_VERSION"));
    println!("harness home: {}", home.display());
    println!("ledger: {}", ledger.display());
    println!(
        "model: {}",
        if model.is_some() { "configured" } else { "unconfigured" }
    );
    Ok(0)
}
