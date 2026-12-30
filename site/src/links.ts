export const SITE = '';
export function onSite(href: string): string {
  return href;
}
export const GITHUB = 'https://github.com/DragonL57/rig';
/** Related links shown in the footer. */
export const ECOSYSTEM = [
  { label: 'Docs', href: 'https://github.com/DragonL57/rig/tree/main/docs' },
  { label: 'Models', href: 'https://github.com/DragonL57/rig/blob/main/site/public/llms.txt' },
  { label: 'flowdown', href: 'https://github.com/localixai/flowdown' },
  { label: 'flowschema', href: 'https://github.com/localixai/flowschema' },
  { label: 'flowapi', href: 'https://github.com/localixai/flowapi' },
] as const;
/** The docs, on this site: each page prerendered from the repository's markdown (src/docs/). */
export const DOCS = '/docs';
export const EDITOR_DOCS = `${DOCS}/editors`;
/** The CI guide and its ready-made workflows. */
export const CI_DOCS = `${DOCS}/ci`;
export const EXAMPLES_DOCS = `${DOCS}/examples`;
/** How another agent calls rig from its shell. */
export const AGENTS_DOCS = `${DOCS}/agents`;
/** The install: one tab per way in (a tab row shows only with several). */
export const INSTALL = [
  ['curl', 'curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh'],
  ['powershell', 'irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex'],
] as const;

/** Usage statistics: Google Analytics 4, loaded only after a visitor's yes on a small card
 *  (src/analytics/). `ga4` is the web stream's measurement id (`G-…`; a malformed one fails the
 *  build), `notice` the card's one sentence.
 *  Undefined: no card, no "Cookie settings" in the footer, no tag. */
export const ANALYTICS: { ga4: string; notice: string; privacy?: string } | undefined = {
  ga4: 'G-Q8WCW7ZLDD',
  notice: 'We count visits with Google Analytics, only with your yes, to see which pages help.',
};
