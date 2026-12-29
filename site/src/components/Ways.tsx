import { CI_DOCS, DOCS, EDITOR_DOCS, onSite } from '../links';
import './Ways.css';

const WAYS = [
  { where: 'In your terminal', runs: 'rig', text: 'Give it a task, watch it work and answer when it asks.', href: `${DOCS}/usage`, link: 'Using rig' },
  { where: 'In your editor', runs: 'rig acp', text: 'The same agent in Zed, VS Code, Neovim, Emacs and others.', href: EDITOR_DOCS, link: 'Set up an editor' },
  { where: 'In CI', runs: 'rig exec', text: 'One task in, your data and an exit code out, within a limit of time and money.', href: CI_DOCS, link: 'The CI guide' },
] as const;

/** The one program by the three commands it is run by. */
export function Ways() {
  return (
    <section className="ways wrap" aria-label="Three ways to run it">
      {WAYS.map(({ where, runs, text, href, link }) => (
        <article key={runs}>
          <h2>{where}</h2>
          <code>{runs}</code>
          <p>
            {text} <a href={onSite(href)}>{link}</a>
          </p>
        </article>
      ))}
    </section>
  );
}
