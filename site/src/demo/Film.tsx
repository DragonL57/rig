import { useEffect, useRef, useState } from 'react';
import { type Chapter, parseCast } from './cast';
import { Player, type Status, THEME } from './player';
import './Film.css';

/** Mono's advance, in em: the font size that fits the recording's columns in the frame. */
const CELL = 0.6;
const PADDING = 32;

/**
 * A real llx run, recorded with asciinema and played into a real terminal that takes no input:
 * it scrolls back, selects and copies like one. It starts when it comes into view; its chapters
 * jump to a command. xterm.js and its styles load in the browser only, after the page: neither
 * holds up its first paint.
 */
export function Film({ src, label }: { src: string; label: string }) {
  const host = useRef<HTMLDivElement>(null);
  const player = useRef<Player | null>(null);
  const [status, setStatus] = useState<Status | 'loading'>('loading');
  // What did not load, when something did not; each try again counts one up.
  const [failed, setFailed] = useState<'code' | 'recording'>();
  const [attempt, setAttempt] = useState(0);
  const [frame, setFrame] = useState(0);
  const [chapters, setChapters] = useState<Chapter[]>([]);

  useEffect(() => {
    let alive = true;
    let cleanup = () => {};
    const fonts = document.fonts.load('14px Mono').catch(() => []);
    const styles = import('@xterm/xterm/css/xterm.css');
    const code = Promise.all([import('@xterm/xterm'), styles]).catch(() => Promise.reject('code' as const));
    const recording = fetch(src)
      .then((r) => (r.ok ? r.text() : Promise.reject()))
      .catch(() => Promise.reject('recording' as const));
    void Promise.all([code, recording, fonts]).then(([[{ Terminal }], text]) => {
      const node = host.current;
      if (!alive || !node) return;
      const cast = parseCast(text);
      const term = new Terminal({
        cols: cast.cols,
        rows: cast.rows,
        disableStdin: true,
        cursorBlink: true,
        scrollback: 2000,
        fontFamily: 'Mono, ui-monospace, monospace',
        lineHeight: 1,
        theme: THEME,
      });
      term.open(node);
      // Its hidden field takes the focus, and xterm.js would keep Tab there for good: the browser has it.
      term.attachCustomKeyEventHandler((event) => event.key !== 'Tab');
      const fit = () => {
        const size = (node.clientWidth - PADDING) / (cast.cols * CELL);
        term.options.fontSize = Math.max(9, Math.min(24, Math.floor(size * 2) / 2));
        // Film.css keeps the room its rows should take; where the face came late or the frame has a
        // scrollbar they take more, and the frame grows rather than cutting the last of them.
        const rows = node.querySelector<HTMLElement>('.xterm-screen')?.offsetHeight ?? 0;
        node.style.minHeight = `${rows + PADDING + node.offsetHeight - node.clientHeight}px`;
      };
      fit();
      const resized = new ResizeObserver(fit);
      resized.observe(node);
      const made = new Player(term, cast, (now, at) => {
        setStatus(now);
        setFrame(at);
      });
      player.current = made;
      setChapters(cast.chapters);
      const seen = new IntersectionObserver(([entry]) => {
        if (!entry?.isIntersecting) return;
        seen.disconnect();
        if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) made.finish();
        else made.play();
      });
      seen.observe(node);
      cleanup = () => {
        seen.disconnect();
        resized.disconnect();
        made.dispose();
      };
    }).catch((what: unknown) => {
      if (alive) setFailed(what === 'code' ? 'code' : 'recording');
    });
    return () => {
      alive = false;
      player.current = null;
      cleanup();
    };
  }, [src, attempt]);

  const current = chapters.reduce((last, chapter, index) => (chapter.frame <= frame ? index : last), -1);
  const toggle = () => {
    if (status === 'playing') player.current?.pause();
    else player.current?.play();
  };

  // A browser keeps a script that failed to load as failed: only the page loaded again asks anew.
  const again = () => {
    if (failed === 'code') return window.location.reload();
    setFailed(undefined);
    setAttempt((made) => made + 1);
  };

  return (
    <>
      <div className="film-room">
        <div ref={host} className="film" role="region" aria-label={label} />
        {failed && (
          <p className="film-failed" role="alert">
            The recording could not load.
            <button type="button" onClick={again}>
              Try again
            </button>
          </p>
        )}
      </div>
      <div className="demo-caption">
        <span className="film-chapters">
          {chapters.map((chapter, index) => (
            <button
              key={chapter.label}
              type="button"
              aria-current={index === current ? 'step' : undefined}
              onClick={() => player.current?.seek(chapter.frame)}
            >
              {chapter.label}
            </button>
          ))}
        </span>
        {!failed && (
          <button type="button" className="film-toggle" disabled={status === 'loading'} onClick={toggle}>
            {status === 'playing' ? 'Pause' : status === 'ended' ? 'Replay' : 'Play'}
          </button>
        )}
      </div>
    </>
  );
}
