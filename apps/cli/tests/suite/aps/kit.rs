//! What the Agent Plugins conformance cases share: a lab (a home of its own, a workspace in it,
//! plugins written beside it), plugins written as files, hook handlers and stdio MCP servers that
//! record what they were given, and `rig exec` run with them. The handlers and servers are POSIX
//! `sh` scripts that use only the shell's built-ins (a plugin must not depend on the client's
//! `PATH`), so what they record does not depend on the environment rig gives them.
//!
//! Every path a case hands rig is filesystem-resolved (the lab's root is canonical), so a path
//! rig reports, or gives a plugin, can be compared with it as it is.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, LazyLock, Mutex};

use flowschema::Schema;
use serde_json::{Value, json};

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply};

/// The canonical identifiers of Agent Plugins 1.1.0's three schemas (§5.2, §7.2.1, §7.3.1).
pub(crate) const PLUGIN_SCHEMA: &str = "https://agent-plugins.org/schemas/1.1.0/plugin.schema.json";
pub(crate) const MCP_SCHEMA: &str = "https://agent-plugins.org/schemas/1.1.0/mcp.schema.json";
pub(crate) const HOOKS_SCHEMA: &str = "https://agent-plugins.org/schemas/1.1.0/hooks.schema.json";

/// The tool calls a child agent's requests carry, and no other: its brief names it.
pub(crate) const CHILD: &str = "You are `scout`";

/// One case's world: a home of its own (`rig` reads nothing of the person's), the workspace the
/// agent works in, and the plugins, handler records and server records beside it.
pub(crate) struct Lab {
    pub(crate) home: Home,
    /// The home, filesystem-resolved.
    pub(crate) root: PathBuf,
    /// The agent's workspace (`-C`).
    pub(crate) work: PathBuf,
}

impl Lab {
    pub(crate) fn new() -> Self {
        let home = Home::new();
        let root = home.path().canonicalize().unwrap();
        let work = root.join("work");
        std::fs::create_dir_all(&work).unwrap();
        Self { home, root, work }
    }

    pub(crate) fn work(&self) -> &str {
        self.work.to_str().unwrap()
    }

    /// A plugin in `plugins/<dir>` whose manifest is the minimal valid one, named `dir`.
    pub(crate) fn plugin(&self, dir: &str) -> Plugin {
        let plugin = self.folder(dir);
        plugin.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": dir}));
        plugin
    }

    /// The folder `plugins/<dir>`, empty: the case writes what it holds.
    pub(crate) fn folder(&self, dir: &str) -> Plugin {
        let root = self.root.join("plugins").join(dir);
        std::fs::create_dir_all(&root).unwrap();
        Plugin { root }
    }

    /// A hook handler whose records are kept under `hooklog/<name>`.
    pub(crate) fn handler(&self, name: &str) -> Handler {
        let log = self.root.join("hooklog").join(name);
        std::fs::create_dir_all(&log).unwrap();
        Handler {
            name: name.into(),
            log,
        }
    }

    /// A stdio MCP server whose starts are kept under `mcplog/<name>`.
    pub(crate) fn server(&self, name: &str) -> Server {
        let log = self.root.join("mcplog").join(name);
        std::fs::create_dir_all(&log).unwrap();
        Server {
            name: name.into(),
            log,
        }
    }

    /// The person's `settings.json`.
    pub(crate) fn settings(&self, settings: &Value) {
        self.home.with_settings(settings);
    }

    /// `rig exec` in the workspace, with each plugin given by `--plugin-dir`, the flags `extra`
    /// and the task `prompt`, run to its end with no terminal.
    pub(crate) fn exec(
        &self,
        model: &Model,
        plugins: &[&Plugin],
        extra: &[&str],
        prompt: &str,
    ) -> Output {
        let dirs: Vec<&Path> = plugins.iter().map(|plugin| plugin.root.as_path()).collect();
        self.run(self.exec_command(model, &dirs, extra, prompt))
    }

    /// The command [`Lab::exec`] runs, with plugin folders given as paths.
    pub(crate) fn exec_command(
        &self,
        model: &Model,
        dirs: &[&Path],
        extra: &[&str],
        prompt: &str,
    ) -> Command {
        let mut args: Vec<String> = ["exec", "-C", self.work()].map(String::from).to_vec();
        for dir in dirs {
            args.push("--plugin-dir".into());
            args.push(dir.to_str().unwrap().into());
        }
        args.extend(extra.iter().map(|arg| (*arg).to_string()));
        args.push(prompt.into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.home.with_model(model, &args)
    }

    /// `command` run to its end with no terminal and nothing on stdin.
    pub(crate) fn run(&self, command: Command) -> Output {
        self.home.exec_command(command, "")
    }

    /// The log, `~/.config/rig/logs/rig.log`, or nothing when none was written.
    pub(crate) fn log(&self) -> String {
        std::fs::read_to_string(self.home.path().join("config/rig/logs/rig.log"))
            .unwrap_or_default()
    }
}

/// A plugin's folder.
pub(crate) struct Plugin {
    pub(crate) root: PathBuf,
}

impl Plugin {
    pub(crate) fn path(&self) -> &str {
        self.root.to_str().unwrap()
    }

    /// `plugin.json`, as `manifest` is.
    pub(crate) fn manifest(&self, manifest: &Value) {
        self.write("plugin.json", &manifest.to_string());
    }

    /// The file `rel` holding `text`, its folders made.
    pub(crate) fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The executable file `rel` holding `text`.
    pub(crate) fn script(&self, rel: &str, text: &str) {
        self.write(rel, text);
        let path = self.root.join(rel);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The folder `rel`.
    pub(crate) fn dir(&self, rel: &str) -> PathBuf {
        let path = self.root.join(rel);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// `rel` a symbolic link to `target`.
    pub(crate) fn link(&self, rel: &str, target: &Path) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, path).unwrap();
    }

    /// The skill `skills/<dir>`, named `dir`, described by `description`.
    pub(crate) fn skill(&self, dir: &str, description: &str) {
        let text =
            format!("---\nname: {dir}\ndescription: {description}\n---\n\n# {dir}\n\nSteps.\n");
        self.skill_text(dir, &text);
    }

    /// `skills/<dir>/SKILL.md`, as `text` is.
    pub(crate) fn skill_text(&self, dir: &str, text: &str) {
        self.write(&format!("skills/{dir}/SKILL.md"), text);
    }

    /// Where `skills/<dir>/SKILL.md` is, absolute.
    pub(crate) fn skill_md(&self, dir: &str) -> String {
        self.root
            .join("skills")
            .join(dir)
            .join("SKILL.md")
            .to_str()
            .unwrap()
            .into()
    }

    /// `hooks.json`, as `hooks` is.
    pub(crate) fn hooks(&self, hooks: &Value) {
        self.write("hooks.json", &hooks.to_string());
    }

    /// `mcp.json`, as `mcp` is.
    pub(crate) fn mcp(&self, mcp: &Value) {
        self.write("mcp.json", &mcp.to_string());
    }

    /// `handler`'s script at `hooks/<its name>`, answering as `says` does; its entry in
    /// `hooks.json`.
    pub(crate) fn handler(&self, handler: &Handler, says: &Says) -> Value {
        self.script(&format!("hooks/{}", handler.name), &handler.script(says));
        json!({"command": format!("./hooks/{}", handler.name)})
    }

    /// `hooks.json` with one handler for each `(event, handler, says)`, in order.
    pub(crate) fn on(&self, entries: &[(&str, &Handler, &Says)]) {
        let mut hooks = serde_json::Map::new();
        for (event, handler, says) in entries {
            let entry = self.handler(handler, says);
            let list = hooks.entry(*event).or_insert_with(|| json!([]));
            list.as_array_mut().unwrap().push(entry);
        }
        self.hooks(&json!({"$schema": HOOKS_SCHEMA, "hooks": hooks}));
    }

    /// `server`'s script at `rel`, recording the variables `env` as it starts.
    pub(crate) fn serve(&self, rel: &str, server: &Server, env: &[&str]) {
        self.script(rel, &server.script(env));
    }

    /// `mcp.json` with one stdio server per `(key, server)`, at `./servers/<server's name>`.
    pub(crate) fn servers(&self, servers: &[(&str, &Server)]) {
        let mut entries = serde_json::Map::new();
        for (key, server) in servers {
            let rel = format!("servers/{}", server.name);
            self.serve(&rel, server, &[]);
            entries.insert(
                (*key).into(),
                json!({"type": "stdio", "command": format!("./{rel}")}),
            );
        }
        self.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": entries}));
    }
}

/// When a handler prints what, and how it ends.
#[derive(Clone, Default)]
pub(crate) struct Says {
    rules: Vec<(Rule, String)>,
    exit: i32,
    before: String,
}

#[derive(Clone)]
enum Rule {
    Always,
    /// Only on the handler's `n`th invocation (from 1).
    Nth(u32),
    /// Only when its input holds one of these.
    When(Vec<String>),
}

impl Says {
    /// Nothing on stdout, exit 0: no opinion.
    pub(crate) fn nothing() -> Self {
        Self::default()
    }

    /// `out` on stdout at every invocation.
    pub(crate) fn always(out: &str) -> Self {
        Self::nothing().or(Rule::Always, out)
    }

    /// `out` on the `n`th invocation only.
    pub(crate) fn nth(n: u32, out: &str) -> Self {
        Self::nothing().or(Rule::Nth(n), out)
    }

    /// `out` when the input holds `needle`.
    pub(crate) fn when(needle: &str, out: &str) -> Self {
        Self::nothing().or(Rule::When(vec![needle.into()]), out)
    }

    /// `out` when the input is a `Stop` outside a continuation (`continuation_active` false).
    pub(crate) fn when_fresh_stop(out: &str) -> Self {
        let needles = [
            "\"continuation_active\":false",
            "\"continuation_active\": false",
        ];
        Self::nothing().or(Rule::When(needles.map(String::from).to_vec()), out)
    }

    /// And `out` when the input holds `needle`.
    pub(crate) fn or_when(self, needle: &str, out: &str) -> Self {
        self.or(Rule::When(vec![needle.into()]), out)
    }

    fn or(mut self, rule: Rule, out: &str) -> Self {
        self.rules.push((rule, out.into()));
        self
    }

    /// Ending with the status `code`.
    pub(crate) fn exit(mut self, code: i32) -> Self {
        self.exit = code;
        self
    }

    /// Running the shell lines `sh` after it records its input and before it answers.
    pub(crate) fn first(mut self, sh: &str) -> Self {
        self.before.push_str(sh);
        self.before.push('\n');
        self
    }
}

/// `text` as one single-quoted `sh` word.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// What one process recorded of how it was started: `KEY=value` fields and its arguments.
#[derive(Debug, Default)]
pub(crate) struct Started {
    pub(crate) fields: BTreeMap<String, String>,
    pub(crate) args: Vec<String>,
}

impl Started {
    pub(crate) fn get(&self, key: &str) -> &str {
        self.fields.get(key).map_or("<missing>", String::as_str)
    }
}

/// The lines that add what `say` prints to `file`, as one record. The hooks of calls made at once
/// run side by side, so a record goes in with one write (`cat`'s): the shell's own printing takes
/// several, and two records would be torn into each other.
fn record(say: &str, file: &Path) -> String {
    let file = quoted(file.to_str().unwrap());
    format!("{{\n{say}\nprintf '\\036'\n}} > {file}.$$\ncat {file}.$$ >> {file}\n")
}

/// The records of a file the scripts append to, one per `\x1e`.
fn records(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut records: Vec<String> = text.split('\u{1e}').map(String::from).collect();
    records.pop();
    records
}

fn started(path: &Path) -> Vec<Started> {
    (records(path).iter())
        .map(|record| {
            let mut started = Started::default();
            for line in record.lines().filter(|line| !line.is_empty()) {
                let (key, value) = line.split_once('=').unwrap_or((line, ""));
                if key == "arg" {
                    started.args.push(value.into());
                } else {
                    started.fields.insert(key.into(), value.into());
                }
            }
            started
        })
        .collect()
}

/// The lines that record a process's start: where it runs, the plugin variables, whether
/// `PLUGIN_DATA` is a folder it can write, whether it held what an earlier run left there,
/// the variables `env` and its arguments.
fn record_start(file: &Path, env: &[&str]) -> String {
    let mut sh = String::from(
        "w=no; s=no\n\
         if [ -n \"$PLUGIN_DATA\" ] && [ -d \"$PLUGIN_DATA\" ]; then\n\
         [ -f \"$PLUGIN_DATA/state\" ] && s=yes\n\
         ( printf x > \"$PLUGIN_DATA/state\" ) 2>/dev/null && w=yes\n\
         fi\n",
    );
    let mut say = String::from(
        "printf 'pid=%s\\n' \"$$\"\n\
         printf 'cwd=%s\\n' \"$(pwd -P)\"\n\
         printf 'root=%s\\n' \"${PLUGIN_ROOT-<unset>}\"\n\
         printf 'data=%s\\n' \"${PLUGIN_DATA-<unset>}\"\n\
         printf 'writable=%s\\n' \"$w\"\n\
         printf 'state=%s\\n' \"$s\"\n\
         printf 'argc=%s\\n' \"$#\"\n",
    );
    for name in env {
        writeln!(say, "printf 'env.{name}=%s\\n' \"${{{name}-<unset>}}\"").unwrap();
    }
    say.push_str("for a in \"$@\"; do printf 'arg=%s\\n' \"$a\"; done");
    sh.push_str(&record(&say, file));
    sh
}

/// A hook handler: a script that records each input and how it was started, then answers.
pub(crate) struct Handler {
    pub(crate) name: String,
    log: PathBuf,
}

impl Handler {
    /// The handler's script, answering as `says` does.
    pub(crate) fn script(&self, says: &Says) -> String {
        let log = |file: &str| quoted(self.log.join(file).to_str().unwrap());
        let mut sh = String::from(
            "#!/bin/sh\ninput=''\n\
             while IFS= read -r line || [ -n \"$line\" ]; do input=\"$input$line\n\"; done\n",
        );
        sh.push_str(&record("printf '%s' \"$input\"", &self.log.join("inputs")));
        writeln!(
            sh,
            "n=0; [ -f {c} ] && read -r n < {c}; n=$((n+1)); printf '%s\\n' \"$n\" > {c}",
            c = log("count")
        )
        .unwrap();
        sh.push_str(&record_start(&self.log.join("starts"), &[]));
        sh.push_str(&says.before);
        for (rule, out) in &says.rules {
            let print = format!("printf '%s' {}", quoted(out));
            match rule {
                Rule::Always => writeln!(sh, "{print}"),
                Rule::Nth(n) => writeln!(sh, "if [ \"$n\" -eq {n} ]; then {print}; fi"),
                Rule::When(needles) => {
                    let patterns: Vec<String> = needles
                        .iter()
                        .map(|needle| format!("*{}*", quoted(needle)))
                        .collect();
                    writeln!(
                        sh,
                        "case \"$input\" in {}) {print};; esac",
                        patterns.join("|")
                    )
                }
            }
            .unwrap();
        }
        writeln!(sh, "printf done > {}\nexit {}", log("finished"), says.exit).unwrap();
        sh
    }

    /// Each input the handler was given, as it read it.
    pub(crate) fn raw(&self) -> Vec<String> {
        records(&self.log.join("inputs"))
    }

    /// Each input the handler was given, as JSON.
    pub(crate) fn inputs(&self) -> Vec<Value> {
        (self.raw().iter())
            .map(|raw| {
                serde_json::from_str(raw).unwrap_or_else(|error| {
                    panic!("a handler's stdin is not JSON ({error}): {raw:?}")
                })
            })
            .collect()
    }

    /// How many times it was run.
    pub(crate) fn runs(&self) -> usize {
        self.raw().len()
    }

    /// How each run was started.
    pub(crate) fn starts(&self) -> Vec<Started> {
        started(&self.log.join("starts"))
    }

    /// Whether a run got to its end.
    pub(crate) fn finished(&self) -> bool {
        self.log.join("finished").exists()
    }
}

/// How a stdio MCP server answers: `initialize`, `tools/list` (one tool, `lookup`) and
/// `tools/call` (`@RESULT@`, a `CallToolResult`), each with the request's id.
const ANSWERS: &str = r#"while IFS= read -r line || [ -n "$line" ]; do
  rest=${line#*\"id\":}
  [ "$rest" = "$line" ] && continue
  id=${rest%%[,\}]*}
  case "$line" in
    *'"tools/call"'*) printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":@RESULT@}" ;;
    *'"tools/list"'*) printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"tools\":[{\"name\":\"lookup\",\"inputSchema\":{\"type\":\"object\"}}]}}" ;;
    *'"initialize"'*) printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{\"tools\":{}},\"serverInfo\":{\"name\":\"test\",\"version\":\"1\"}}}" ;;
    *) printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":$id,\"error\":{\"code\":-32601,\"message\":\"no such method\"}}" ;;
  esac
done
"#;

/// A stdio MCP server: a script that records how it was started, then answers as [`ANSWERS`]
/// says, its tool's result [`Server::result`].
pub(crate) struct Server {
    pub(crate) name: String,
    log: PathBuf,
}

impl Server {
    pub(crate) fn script(&self, env: &[&str]) -> String {
        let mut sh = String::from("#!/bin/sh\n");
        sh.push_str(&record_start(&self.log.join("starts"), env));
        let result = self.result().to_string().replace('"', "\\\"");
        sh.push_str(&ANSWERS.replace("@RESULT@", &result));
        sh
    }

    /// The `CallToolResult` its tool answers with.
    pub(crate) fn result(&self) -> Value {
        json!({"content": [{"type": "text", "text": self.reply()}]})
    }

    /// How each start was made.
    pub(crate) fn starts(&self) -> Vec<Started> {
        started(&self.log.join("starts"))
    }

    /// Whether it was ever started.
    pub(crate) fn started(&self) -> bool {
        !self.starts().is_empty()
    }

    /// The text its tool answers.
    pub(crate) fn reply(&self) -> String {
        format!("MCP-REPLY-{}", self.name)
    }
}

/// The model runs `source` with `mcp`: a program over the session's servers.
pub(crate) fn program(source: &str) -> Reply {
    Reply::call("mcp", json!({ "input": source }))
}

/// What a program calls the server `key`.
fn called(key: &str) -> String {
    key.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
}

/// The model asks for the tools of the plugin server `key`, which starts it.
pub(crate) fn connect(key: &str) -> Reply {
    program(&format!("print(await types(\"{}\"))", called(key)))
}

/// The model calls the tool `lookup` of the plugin server `key`, and reads what it gave.
pub(crate) fn lookup(key: &str) -> Reply {
    let call = format!("{}.lookup({{q: \"weather\"}})", called(key));
    program(&format!("print(await {call})"))
}

/// The model runs `command` with `bash`.
pub(crate) fn bash(command: &str) -> Reply {
    Reply::call("bash", json!({ "command": command }))
}

/// The model runs `command` with `bash`, asking to leave the sandbox: what the default mode asks
/// the person, and `exec` with no one to ask refuses, unless something settles it.
pub(crate) fn escalated(command: &str) -> Reply {
    Reply::call("bash", json!({"command": command, "escalate": true}))
}

/// A model that answers `text` at once.
pub(crate) fn answering(text: &str) -> Model {
    Model::start(vec![Reply::done(text)])
}

/// Every request the model received, as one text.
pub(crate) fn everything(model: &Model) -> String {
    (model.requests().iter())
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A run that ended well: its status 0, else what it said.
pub(crate) fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

/// The plugin's error stream, as text.
pub(crate) fn stderr(out: &Output) -> String {
    text(&out.stderr)
}

/// What keeps `value` from being the hooks schema's definition `name` (`preToolUseInput`…).
pub(crate) fn mismatches(name: &str, value: &Value) -> Vec<String> {
    type Compiled = BTreeMap<String, Arc<Schema>>;
    static ROOT: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../fixtures/aps/hooks.schema.json")).unwrap()
    });
    static COMPILED: LazyLock<Mutex<Compiled>> = LazyLock::new(Mutex::default);
    let schema = {
        let mut cache = COMPILED.lock().unwrap();
        Arc::clone(cache.entry(name.into()).or_insert_with(|| {
            let mut schema = ROOT.clone();
            assert!(schema["$defs"].get(name).is_some(), "no definition {name}");
            let object = schema.as_object_mut().unwrap();
            for key in ["properties", "required", "additionalProperties", "type"] {
                object.remove(key);
            }
            object.insert("$ref".into(), json!(format!("#/$defs/{name}")));
            Arc::new(Schema::new(&schema))
        }))
    };
    schema.mismatches(value)
}

/// `input` holds exactly the event's input definition: no property it does not define.
pub(crate) fn conforms(name: &str, input: &Value) {
    let found = mismatches(name, input);
    assert!(found.is_empty(), "not {name}: {found:?}\n{input}");
}
