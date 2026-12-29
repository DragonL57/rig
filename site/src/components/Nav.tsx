import { GitHubIcon } from './GitHubIcon';
import { DOCS, GITHUB, onSite } from '../links';
import './Nav.css';

/** The bar over every page: `Rig / CLI` on the left, and Docs + GitHub on the right. */
export function Nav({ at = 'home' }: { at?: 'home' | 'docs' | 'elsewhere' }) {
  return (
    <>
      <a className="skip" href="#main">
        Skip to the content
      </a>
      <header className="nav wrap">
        <div className="nav-brand">
          <a className="nav-parent" href={GITHUB}>
            Rig
          </a>
          <span className="nav-sep" aria-hidden="true">
            /
          </span>
          <a className="wordmark" href={at === 'home' ? '#top' : onSite('/')} aria-label="Rig CLI home" aria-current={at === 'home' ? 'page' : undefined}>
            CLI
          </a>
        </div>
        <nav className="nav-links" aria-label="Site">
          <a className="nav-link" href={onSite(DOCS)} aria-current={at === 'docs' ? 'true' : undefined}>
            Docs
          </a>
          <a className="gh" href={GITHUB} aria-label="rig on GitHub" title="GitHub">
            <GitHubIcon size={20} />
          </a>
        </nav>
      </header>
    </>
  );
}
