import { GITHUB } from '../links';
import { Race } from './Race';

/** benchmark/weight, 2026-12-26.json for llx, 2026-12-29.json for Freehand and 2026-12-21.json for the others:
 *  the milliseconds until one can type, the memory at rest and the size on disk, the median of ten launches with no model call. */
const AGENTS = [
  { name: 'llx', ms: 7.1, more: ['14 MB', '4.7 MB'] },
  { name: 'Codex CLI', ms: 68, more: ['74 MB*', '385 MB'] },
  { name: 'jcode', ms: 154, more: ['98 MB', '182 MB'] },
  { name: 'Claude Code', ms: 180, more: ['187 MB', '337 MB'] },
  { name: 'Freehand', ms: 186, more: ['75 MB', '44 MB'] },
  { name: 'pi', ms: 193, more: ['185 MB', '125 MB'] },
  { name: 'Copilot CLI', ms: 461, more: ['325 MB', '192 MB'] },
  { name: 'OpenCode', ms: 2159, more: ['873 MB', '361 MB'] },
];

/** How light it is, beside the others: each bar grows for the very time that agent takes to start. */
export function Weight() {
  return (
    <Race
      id="weight"
      title="Ready before you are"
      lead="Time from Enter until you can type. Each bar grows for exactly as long as that agent takes to start."
      bars="Start"
      columns={['Memory', 'On disk']}
      agents={AGENTS}
      said={(ms) => `${ms.toLocaleString('en-US')} ms`}
    >
      llx 0.16.0 and the others as released on 2026-12-21 (Freehand 0.2.1 on 2026-12-29), on an Apple M5: the median of ten launches, no model called.{' '}
      <span className="race-star">* Its own server beside it is not counted. </span>
      A smaller agent, not shown, starts faster still.{' '}
      <a href={`${GITHUB}/tree/main/benchmark/weight`}>Versions and script</a>
    </Race>
  );
}
