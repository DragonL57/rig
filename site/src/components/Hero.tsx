import { DOCS, INSTALL, onSite } from '../links';
import { Film } from '../demo/Film';
import { InstallCommand } from './InstallCommand';
import './Hero.css';

/** What the film shows, for whoever does not see it. */
const SHOWN =
  "One rig session on gpt-6.1-terra, the model's waits sped up. Asked to write six modules, it splits into six agents that work at the same time; one is opened and patches its file, and 69 tests pass. Asked where free shipping should start, it calls a shop's MCP server 253 times from short programs and answers with a card: as its slider moves, the orders that ship free, their cost and a bar chart by country follow. The card's button sends the choice back, src/config.ts is patched and the tests run again. A summary follows with three figures, a formula, a table and steps. Then, from the shell, git diff is piped to rig exec, which answers in JSON";

/** What rig is in its line, how to have it, and a real run of it as large as the page. */
export function Hero() {
  return (
    <section className="hero wrap">
      <h1>A lightweight, high-performance coding agent for your terminal, editor and CI</h1>
      <div className="hero-row">
        <p className="lede">
          One program of 5 to 7&nbsp;MB, any model you pick, and no service left running.
        </p>
        <div className="hero-have">
          <InstallCommand tabs={INSTALL} />
          <p className="hero-under">
            macOS and Linux, <a href={onSite(`${DOCS}/install#windows`)}>Windows in beta</a>. Free, MIT.
          </p>
        </div>
      </div>
      <figure className="hero-demo">
        <Film src={onSite('/demo-rig.cast')} label={SHOWN} />
      </figure>
    </section>
  );
}
