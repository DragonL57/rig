import { OPEN } from '../analytics/card';
import { measurementId } from '../analytics';
import { DOCS, ECOSYSTEM, GITHUB, onSite } from '../links';
import './Footer.css';

/** Under every page: product row and related links. */
export function Footer() {
  return (
    <footer className="foot wrap">
      <div className="foot-row">
        <span>MIT-licensed</span>
        <nav aria-label="Footer">
          <a href={onSite(DOCS)}>Docs</a>
          <a href={GITHUB}>GitHub</a>
          <a href={`${GITHUB}/blob/main/MODELS.md`}>Models</a>
          <a href={`${GITHUB}/blob/main/CHANGELOG.md`}>Changelog</a>
          {measurementId() && (
            <button type="button" className="foot-consent" {...{ [OPEN]: '' }}>
              Cookie settings
            </button>
          )}
        </nav>
      </div>
      <div className="foot-eco">
        <nav aria-label="Related links">
          {ECOSYSTEM.map((link) => (
            <a key={link.href} href={link.href}>
              {link.label}
            </a>
          ))}
        </nav>
      </div>
    </footer>
  );
}
