// The engine's own side: what a program finds around it (its servers, `print`, `sh`, `types`, the
// variables the programs before it left) and what becomes of it. All it asks for goes to rig as a line
// and comes back as one; nothing here reaches anything else. It is in a world of its own, so nothing a
// program does to the `JSON` or the `Promise` of the programs' `world` changes how rig is spoken to.
(world) => {
  const said = [], waiting = new Map(), unheard = new Map();
  // The words of a program that are never a variable of its own.
  const literal = ["true", "false", "null", "this", "debugger"];
  const own = [...literal, ...Object.getOwnPropertyNames(world)];
  let calls = 0, over = false, lasts = true, failure = null, variables = null, words = [];
  // The names of the variables left so far.
  const left = new Set();

  const is = (kind, value) => Object.prototype.toString.call(value) === `[object ${kind}]`;
  // A call printed before it is answered would read as an empty object.
  const unwaited = "[a promise: `await` it for what it gives]";
  // What JSON has no word for, as a program would have it read: half a character, a map, an error.
  const wordy = (value) => typeof value === "bigint" || is("Error", value);
  const plain = (_, value) =>
    typeof value === "string" ? value.toWellFormed()
    : wordy(value) ? String(value)
    : is("Map", value) ? Object.fromEntries(value)
    : is("Set", value) ? [...value]
    : is("Promise", value) ? unwaited
    : value;
  const text = (value) => typeof value === "string" ? value
    : wordy(value) ? String(value) : JSON.stringify(value, plain) ?? String(value);
  const say = (frame) => said.push(JSON.stringify(frame, plain));

  // Its failure is made as it is asked, where the program's own line is still known; `read` makes of
  // what comes back what the program gets, or throws what is wrong with it. A program that failed asks
  // for nothing more: what it left running would go on with the work without it.
  const ask = (kind, what, read = (gave) => gave) => new Promise((give, fail) => {
    if (failure !== null) return;
    waiting.set(++calls, { give, fail, read, failure: new Error() });
    say({ ask: { id: calls, [kind]: what } });
  });
  // A command that failed throws: a program that did not look would go on as if it were done.
  const stdout = (ran) => {
    if (ran.code === 0) return ran.stdout;
    const told = (ran.stderr.trim() || ran.stdout.trim()).slice(-2000);
    throw { message: `the command exited ${ran.code}${told && `: ${told}`}`, ...ran };
  };
  // What went wrong and where in the program, whose first line is the second of what runs.
  const why = (error) => {
    if (!is("Error", error)) return typeof error === "string" ? error : `it threw ${text(error)}`;
    const places = (error.stack ?? "").split("\n").filter((line) => line.includes("program:"))
      .map((line) => line.replace(/program:(\d+)/, (_, at) => `program:${at - 1}`));
    const absent = /could not load module/.test(error.message);
    if (absent) places.push("There are no modules here: `sh` runs commands and writes files.");
    return [String(error), ...places].join("\n");
  };

  const print = (...values) => { say({ print: values.map(text).join(" ") }); };
  const named = (name, value) => Object.assign(value, { toString: () => name });
  // What a link leads to only the server that gave it can say, so the link itself is asked. One thing
  // is there most often: its text, or its bytes in base64.
  const inside = ({ contents: [one, ...more] }) => more.length ? [one, ...more] : one?.text ?? one?.blob;
  const linked = (server) => (gave) => {
    for (const block of is("Array", gave?.content) ? gave.content : [])
      if (block?.type === "resource_link")
        hide(block, "read", () => ask("read", { server, uri: String(block.uri) }, inside));
    return gave;
  };
  const tool = (server, name) => named(`${server}.${name}`, (args) =>
    ask("call", { server, tool: name, arguments: args ?? {} }, linked(server)));
  // Every name is a tool but those the language itself asks an object for.
  const names = ["toString", "toJSON", Symbol.toPrimitive];
  const server = (name) => new Proxy({}, {
    get: (_, key) => names.includes(key) ? () => name
      : key === "then" || typeof key === "symbol" ? undefined : tool(name, key),
  });
  const given = {
    print,
    console: { log: print, info: print, warn: print, error: print, debug: print },
    sh: (command, input, network) => {
      const args = { command: String(command), input: input == null ? null : text(input) };
      if (network === true) args.network = true;
      return ask("sh", args, stdout);
    },
    types: (of = "") => ask("types", String(of)),
  };

  const put = (name, value) => Object.defineProperty(world, name,
    { value, writable: true, configurable: true, enumerable: true });
  const hide = (at, name, value) => Object.defineProperty(at, name, { value });
  // The engine's word that a promise was rejected with nobody waiting for it, or that someone came to
  // wait after all.
  for (const at of [globalThis, world]) hide(at, "__unheard", (promise, reason, heard) => {
    heard ? unheard.delete(promise) : unheard.set(promise, reason);
  });
  // A program's own way to its variables: `get` and `set` of a name.
  hide(world, "__within", (get, set) => { variables = { get, set }; });

  // The program's variables left to the next: each of its words that names one in there, as nothing
  // lists them, becomes a name of the world's that reads and sets it where it is, so a function that
  // uses it goes on with the same one. Their names.
  const leave = () => words.filter((word) => {
    if (variables === null) return false;
    const { get, set } = variables;
    const before = Object.getOwnPropertyDescriptor(world, word);
    delete world[word];
    try {
      get(word);
    } catch {
      // No variable of its own, or one it never came to: whose the name was, it stays.
      if (before) Object.defineProperty(world, word, before);
      return false;
    }
    Object.defineProperty(world, word, {
      get: () => get(word),
      // One that cannot be set leaves its name to the new value.
      set: (value) => { try { set(word, value); } catch { put(word, value); } },
      configurable: true, enumerable: true,
    });
    left.add(word);
    return true;
  });

  return {
    // What runs of the program `line` brings, its world made ready; nothing for an answer that came
    // when its program was over.
    begin: (line) => {
      const { servers, program } = JSON.parse(line);
      if (program === undefined) return null;
      [over, failure, variables] = [false, null, null];
      unheard.clear();
      for (const name in given) put(name, given[name]);
      for (const name of servers) put(name, server(name));
      const around = new Set([...own, ...Object.keys(given), ...servers]);
      words = [...new Set(program.match(/[\p{L}$_][\p{L}\p{N}$_]*/gu))].filter((word) => !around.has(word));
      return "(async () => { __within((__name) => eval(__name), "
        + `(__name, __value) => eval(__name + " = __value"));\n${program}\n})()`;
    },
    // The program runs: `running` is its promise.
    watch: (running) => Promise.prototype.then.call(
      running,
      () => { over = true; },
      // Said first in words that need no memory, as it may have failed for want of it.
      (error) => { over = true; failure = "it threw"; failure = why(error); },
    ),
    // It never ran, or was stopped; `settled`: with nothing of it left running.
    fail: (reason, settled) => {
      [failure, over, lasts] = [why(reason), true, settled];
      waiting.clear();
    },
    answer: (line) => {
      const { id, gave, failed } = JSON.parse(line);
      const { give, fail, read, failure } = waiting.get(id);
      waiting.delete(id);
      try {
        if (failed !== undefined) throw { message: failed };
        give(read(gave));
      } catch (why) {
        fail(Object.assign(failure, why));
      }
    },
    // Whether nothing more can come: it ended with every call it made answered, or waits for what no
    // call will bring.
    ended: () => waiting.size === 0,
    // What it said since, its end with it once it `ended`; `full`: with next to no room left for data.
    said: (ended, full) => {
      if (ended) {
        // With no room nothing more could be said: the variables go first, and the engine after.
        if (full) {
          lasts = false;
          variables = null;
          for (const word of left) delete world[word];
        }
        const [lost] = unheard.values();
        if (!over) failure = "it waits for a promise that nothing will settle";
        else if (failure === null && unheard.size) failure = `a call it did not wait for failed: ${why(lost)}`;
        if (failure !== null && full) failure += "\nIts data did not fit in the memory programs have.";
        say({ end: { why: failure, left: lasts ? leave() : null } });
      }
      return said.splice(0).map((line) => `${line}\n`).join("");
    },
    // Whether the engine can run another.
    lasts: () => lasts,
  };
}
