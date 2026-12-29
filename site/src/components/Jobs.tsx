import { DOCS, GITHUB, onSite } from '../links';
import { Race } from './Race';

/** benchmark/compare/2026-12-25.json, and 2026-12-29-jcode.json for Freehand and jcode: the median seconds
 *  of each job (74 calls to an MCP server, nine bugs, six modules) and the cents one of each costs. */
const AGENTS = [
  { name: 'llx', jobs: [8, 18.4, 14.4], cents: 2.2 },
  { name: 'OpenCode', jobs: [10.05, 33.2, 48.4], cents: 2.8 },
  { name: 'Claude Code', jobs: [22.6, 38.8, 44.8], cents: 3.3 },
  { name: 'jcode', jobs: [20.5, 43.9, 42.1], cents: 2.9 },
  { name: 'pi', jobs: [29.5, 29.2, 51.2], cents: 2.3 },
  { name: 'Freehand', jobs: [46.3, 37, 37.5], cents: 2.2 },
  { name: 'Copilot CLI', jobs: [23.8, 63.6, 55.1], cents: 3.9 },
  { name: 'Codex CLI', jobs: [20.1, 47.5, 121.8], cents: 4.7 },
];
const seconds = (s: number) => `${s < 10 ? s.toFixed(1) : Math.round(s)} s`;

/** How soon it is done, beside the others: the three jobs one after another. */
export function Jobs() {
  return (
    <Race
      id="jobs"
      title="Done before the rest"
      lead={
        <>
          Time to finish three jobs on the same model. llx does the independent parts of each{' '}
          <a href={onSite(`${DOCS}/tools#split`)}>at the same time</a>. The bars are sped up thirty times.
        </>
      }
      bars="All three"
      columns={['74 MCP calls', 'Nine bugs', 'Six modules', 'Price']}
      agents={AGENTS.map(({ name, jobs, cents }) => ({
        name,
        ms: jobs.reduce((sum, s) => sum + s, 0) * 1000,
        more: [...jobs.map(seconds), `${cents}¢`],
      }))}
      said={(ms) => seconds(ms / 1000)}
      sped={30}
    >
      llx 0.16.0 and the others as released on 2026-12-25 (Freehand 0.2.1 and jcode 1.12.0 on 2026-12-29), on DeepSeek V4.1 Flash at low effort: medians of two to ten runs, every one solved.
      Freehand and jcode ran four days after llx, the others nine hours before it; an older llx, run beside those and again beside 0.16.0, took 78 s, then 82 s.{' '}
      <a href={`${GITHUB}/blob/main/benchmark/README.md#popular-agents-one-model`}>Every run and the script</a>
    </Race>
  );
}
