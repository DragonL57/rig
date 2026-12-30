//! The interface's thread: it takes what came (the server's frames, the terminal's keys), sends
//! what the person did as commands and replies, and draws, until the session is over.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::client::Client;
use protocol::{Command, Done, Event};
use ratatui::text::Line;

use super::app::{Action, App};
use super::event::{Input, Out};
use super::screen::Screen;
use super::{live, style, terminal};

/// How often the live area is redrawn while something runs (the spinner's frame).
pub(super) const FRAME: Duration = Duration::from_millis(80);
/// How long the interface waits for input while nothing runs.
const IDLE: Duration = Duration::from_secs(1);
/// How long a command the person waits on may take.
pub(super) const ANSWER: Duration = Duration::from_secs(5);
/// Characters that came at once and are taken for a paste: a terminal that does not mark pastes
/// (Terminal.app's drag, by common report) sends a dropped path as keys, more at once than a
/// person types; its paths become marks then, not only at Enter.
const BURST: usize = 4;

/// What the interface needs beside its state: the server, and how to end at once.
pub(super) struct Seat {
    pub client: Client,
    /// Ctrl-C twice: the process ends now.
    pub quit_now: fn() -> !,
}

/// The terminal as frames are drawn on it.
type Terminal = Screen<Box<dyn io::Write>>;

/// Runs until the session is over; what to say once the terminal is given back.
pub(super) fn draw(mut app: App, inbox: &Receiver<Input>, seat: &Seat) -> Vec<Line<'static>> {
    let mut screen = Screen::new(terminal::out(), style::colour_on(&io::stdout()));
    let mut over = false;
    let mut shown = None;
    let mut painted_sel: Vec<(usize, usize, usize)> = vec![];
    let mut painted_scroll = None;
    while !over {
        let wait = if app.moving() { FRAME } else { IDLE };
        let first = match inbox.recv_timeout(wait) {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Everything that came at once is drawn once. Many characters at once are a paste from
        // a terminal that does not mark pastes (a dropped file among them).
        let mut typed = 0;
        for input in first.into_iter().chain(inbox.try_iter()) {
            if let Input::Key(key) = &input
                && matches!(key.code, crossterm::event::KeyCode::Char(_))
            {
                typed += 1;
            }
            let action = app.input(input, Instant::now());
            over |= act(action, &mut app, &mut screen, &mut shown, seat);
            flush(&mut app, &seat.client);
        }
        if typed >= BURST && app.questions.is_empty() {
            app.adopt_paths();
        }
        let now = Instant::now();
        app.poll(now);
        app.write_frame(now);
        flush(&mut app, &seat.client);
        if app.take_replay() {
            let _ = screen.reset();
            shown = None;
            painted_sel.clear();
            painted_scroll = None;
        }
        let history = app.take_history();
        let drawn = match over {
            true => (vec![], None),
            false => live::render(&app, now),
        };
        let content = app.content_rows();
        let sel = super::screen::Selection {
            content,
            spans: app.highlight(content),
        };
        // An idle tick or a key that changed nothing draws nothing, unless the viewport or the
        // selection changed: scrolling must repaint even while the live area is still.
        if history.blocks.is_empty()
            && shown.as_ref() == Some(&drawn)
            && sel.spans == painted_sel
            && painted_scroll == Some(app.scroll)
        {
            continue;
        }
        painted_sel.clone_from(&sel.spans);
        painted_scroll = Some(app.scroll);
        if app.scrolled() {
            let _ = screen.show_view(
                super::screen::Viewport {
                    from: app.scroll,
                    lines: &app.rendered,
                },
                &drawn.0,
                drawn.1,
                app.height,
                app.width,
                &sel,
            );
        } else {
            let _ = screen.frame_selected(history, &drawn.0, drawn.1, app.height, app.width, &sel);
            let (rows, hard) = screen.printed();
            app.set_printed(rows, hard);
        }
        app.set_view(screen.row_map());
        shown = Some(drawn);
    }
    let _ = screen.clear();
    match app.left {
        true => app.farewell(),
        false => vec![],
    }
}

/// What the person asked for that the interface cannot do itself; whether the session is over.
fn act(
    action: Option<Action>,
    app: &mut App,
    screen: &mut Terminal,
    shown: &mut Option<(Vec<Line<'static>>, Option<super::screen::Cursor>)>,
    seat: &Seat,
) -> bool {
    match action {
        Some(Action::Stop(session)) => stop(screen, app, seat, session),
        Some(Action::Editor) => {
            let _ = screen.clear();
            let text = terminal::editor(&app.composer.text());
            // Notepad ends its lines as Windows does.
            let text = super::composer::cleaned(&text);
            app.composer.set(text.trim_end_matches('\n'));
            // The editor left the terminal's contents and its scrollback undefined: draw the
            // whole transcript again, as after a suspend.
            app.redraw();
            *shown = None;
        }
        Some(Action::Suspend) => {
            let _ = screen.clear();
            terminal::suspend();
            // The terminal may have been cleared or resized while away: draw the whole transcript.
            app.redraw();
            // The window may have been resized meanwhile, and the live area is drawn again.
            if let Ok((width, height)) = crossterm::terminal::size() {
                app.input(Input::Resize(width, height), Instant::now());
            }
            *shown = None;
        }
        Some(Action::Clipboard) => match super::attach::clipboard(&app.pasted) {
            Ok((Some(path), _)) => app.composer.attach(path),
            Ok((None, text)) => {
                app.input(Input::Paste(text), Instant::now());
            }
            Err(why) => {
                app.event(Event::Note(why), Instant::now());
            }
        },
        Some(Action::Copy(text)) => {
            app.event(Event::Note(super::clipboard::copy(&text)), Instant::now());
        }
        Some(Action::CopySelection { plain, html }) => {
            app.event(
                Event::Note(super::clipboard::copy_selection(&plain, html.as_deref())),
                Instant::now(),
            );
        }
        // Every lane is stopped, its prompt given nothing; the server waits for them.
        Some(Action::QuitNow) => {
            app.leave();
            app.outbox.push(Out::Call(Command::QuitAll));
        }
        Some(Action::Quit) => app.leave(),
        Some(Action::Over) => return true,
        None => {}
    }
    false
}

/// What the interface has to send, in order.
fn flush(app: &mut App, client: &Client) {
    for out in app.outbox.drain(..) {
        match out {
            Out::Call(command) => client.send(command),
            Out::Reply(id, reply) => client.reply(id, reply),
        }
    }
}

/// Stop the task; asked a second time, quit at once, as Ctrl-C twice does outside the interface.
fn stop(screen: &mut Terminal, app: &mut App, seat: &Seat, session: String) {
    let asked = seat.client.call(Command::Interrupt { session }, ANSWER);
    if matches!(asked, Some(Done::Interrupted { again: true })) {
        let history = app.take_history();
        let _ = screen.frame(history, &[], None, app.height, app.width);
        let _ = screen.clear();
        terminal::restore();
        terminal::say(&app.farewell());
        (seat.quit_now)();
    }
}
