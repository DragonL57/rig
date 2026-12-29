//! Where the model's programs run: a JavaScript engine in a process of its own, `rig` started as
//! [`ENGINE`], with two pipes to the rig that started it and nothing else. The language it runs has no
//! file, network or process in it, and the process is confined as a command that only reads is (B3):
//! what a program does, it asks rig for, a line at a time (`prelude.js`), and rig does it, each call
//! with its hooks and its gate (`program`). One engine runs a session's programs, each a function of its
//! own that finds the variables the ones before it left.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{
    CatchResultExt, CaughtError, Context, Ctx, Error, Function, Object, Persistent, Runtime, Value,
    qjs,
};

/// The argument that makes `rig` the engine.
pub const ENGINE: &str = "--mcp-engine";

const PRELUDE: &str = include_str!("engine/prelude.js");
/// What the data of a session's programs may take.
const MEMORY: usize = 512 << 20;
/// What still fits in it where there is room for another program: 16 MB, let go at once.
const ROOM: &str = "() => { new ArrayBuffer(16 << 20) }";
/// What is added to it once it is full, for what is left to say.
const MORE: usize = 32 << 20;
/// What is said of a program that left no room to say it.
const FULL: &[u8] =
    b"{\"end\":{\"why\":\"its data did not fit in the memory programs have\",\"left\":null}}\n";
/// The stack its calls may take, and that of the thread they run on, which holds the engine's too.
const STACK: usize = 4 << 20;
const THREAD: usize = 4 * STACK;
/// How long a program may compute between two answers: one that never ends is stopped.
const COMPUTING: Duration = Duration::from_secs(10);
/// What it gets then to let go of what it began.
const GRACE: Duration = Duration::from_millis(250);

/// The engine of the process, on its standard streams; the code to exit with.
pub fn engine() -> i32 {
    match serve(|| io::stdin().lock(), || io::stdout().lock(), COMPUTING) {
        true => 0,
        false => 1,
    }
}

/// The programs `input` brings, each run to its end before the next, on a thread with room for their
/// calls: all they ask goes to `output`, and the answers come on `input`. Whether the engine lasted
/// until there were no more, or said that it ends with one.
fn serve<I: BufRead, O: Write>(
    input: impl FnOnce() -> I + Send,
    output: impl FnOnce() -> O + Send,
    computing: Duration,
) -> bool {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().name("rig-mcp-engine".into());
        let thread = thread.stack_size(THREAD);
        let running = thread.spawn_scoped(scope, || run(input(), output(), computing).is_ok());
        running.is_ok_and(|running| running.join().unwrap_or(false))
    })
}

/// Until when the code that runs may.
#[derive(Clone)]
struct Clock(Arc<Mutex<Instant>>);

impl Clock {
    fn allow(&self, time: Duration) {
        *crate::lock(&self.0) = Instant::now() + time;
    }

    fn late(&self) -> bool {
        Instant::now() > *crate::lock(&self.0)
    }
}

fn run(mut input: impl BufRead, mut output: impl Write, computing: Duration) -> Result<(), Error> {
    let clock = Clock(Arc::new(Mutex::new(Instant::now() + computing)));
    let watched = clock.clone();
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(MEMORY);
    runtime.set_max_stack_size(STACK);
    runtime.set_interrupt_handler(Some(Box::new(move || watched.late())));
    runtime.set_host_promise_rejection_tracker(Some(Box::new(|ctx, promise, reason, heard| {
        let unheard = ctx.globals().get::<_, Function<'_>>("__unheard");
        let _ = unheard.and_then(|unheard| unheard.call::<_, ()>((promise, reason, heard)));
    })));
    let (world, own) = (Context::full(&runtime)?, Context::full(&runtime)?);
    let global = world.with(|ctx| Persistent::save(&ctx, ctx.globals()));
    let host = own.with(|ctx| {
        let side: Function<'_> = ctx.eval(PRELUDE)?;
        let host: Object<'_> = side.call((global.restore(&ctx)?,))?;
        Ok::<_, Error>(Persistent::save(&ctx, host))
    })?;
    let mut line = String::new();
    while input.read_line(&mut line)? > 0 {
        let steps = |ctx: Ctx<'_>| {
            let host = host.clone().restore(&ctx)?;
            let time = (&clock, computing);
            steps(&ctx, &host, time, &line, &mut input, &mut output)
        };
        match world.with(steps) {
            Ok(true) => line.clear(),
            Ok(false) => break,
            // With no memory left the engine has no words of its own.
            Err(Error::Exception | Error::Allocation) => {
                output.write_all(FULL)?;
                output.flush()?;
                break;
            }
            Err(why) => return Err(why),
        }
    }
    Ok(())
}

/// The program `first` brings, run to its end; whether the engine can run another.
fn steps<'js>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    (clock, computing): (&Clock, Duration),
    first: &str,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<bool, Error> {
    // All of it at hand before the program runs, which may leave no room to look for anything.
    let side = |name: &str| host.get::<_, Function<'js>>(name);
    let (answer, fail) = (side("answer")?, side("fail")?);
    let (ended, said, lasts) = (side("ended")?, side("said")?, side("lasts")?);
    let room: Function<'js> = ctx.eval(ROOM)?;
    clock.allow(computing);
    let Some(program) = side("begin")?.call::<_, Option<String>>((first,))? else {
        return Ok(true);
    };
    match started(ctx, &program) {
        Ok(running) => side("watch")?.call::<_, ()>((running,))?,
        Err(why) => fail.call::<_, ()>((why, true))?,
    }
    // Whether all there was to do is done in time. A job that throws ends itself alone; what it meant
    // to a promise is that promise's.
    let done = || {
        while ctx.drain_jobs().is_err() && !clock.late() {}
        !clock.late()
    };
    let mut line = String::new();
    loop {
        if !done() {
            // What goes on job by job has queued its next, which only the engine's end takes back.
            clock.allow(GRACE);
            let settled = done();
            clock.allow(computing);
            let why = format!("it computed for {} s without an end", computing.as_secs());
            fail.call::<_, ()>((why, settled))?;
        }
        // Looked at from here: what wants for memory is no error a program could catch.
        let full = room.call::<_, ()>(()).catch(ctx).is_err();
        if full {
            widen(ctx);
        }
        let ended: bool = ended.call(())?;
        let frames: String = said.call((ended, full))?;
        output.write_all(frames.as_bytes())?;
        output.flush()?;
        if ended {
            return lasts.call(());
        }
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(false);
        }
        clock.allow(computing);
        answer.call::<_, ()>((line.as_str(),))?;
    }
}

/// More room for the engine whose programs filled what they have: enough to say so.
fn widen(ctx: &Ctx<'_>) {
    // SAFETY: the context is alive, and its runtime is alive with it.
    let runtime = unsafe { qjs::JS_GetRuntime(ctx.as_raw().as_ptr()) };
    // SAFETY: the runtime is of this thread alone, and the call sets one number of its.
    unsafe { qjs::JS_SetMemoryLimit(runtime, (MEMORY + MORE) as _) };
}

/// `program` begun: its promise, or what is wrong with it.
fn started<'js>(ctx: &Ctx<'js>, program: &str) -> Result<Value<'js>, Value<'js>> {
    let mut how = EvalOptions::default();
    how.strict = false;
    how.filename = Some("program".into());
    let running = ctx.eval_with_options::<Value<'js>, _>(program, how);
    running.catch(ctx).map_err(|why| match why {
        CaughtError::Exception(thrown) => thrown.into_value(),
        CaughtError::Value(thrown) => thrown,
        CaughtError::Error(why) => {
            let why = rquickjs::String::from_str(ctx.clone(), &why.to_string());
            why.map_or_else(|_| Value::new_undefined(ctx.clone()), Into::into)
        }
    })
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
