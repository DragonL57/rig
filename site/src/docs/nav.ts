/** The docs' one table of contents: the groups in order, each page's slug and its markdown in the
 *  repository. A page's title (its first heading) and description (its first paragraph) come from
 *  the markdown; a page is reached at /docs/<slug>. */
export type NavPage = { slug: string; source: string };
export type NavGroup = { title: string; blurb: string; pages: NavPage[] };

export const NAV: NavGroup[] = [
  {
    title: 'Start',
    blurb: 'Install rig, pick a model, run it in a terminal or connect your editor.',
    pages: [
      { slug: 'install', source: 'docs/install.md' },
      { slug: 'usage', source: 'docs/usage.md' },
      { slug: 'editors', source: 'docs/editors.md' },
    ],
  },
  {
    title: 'CI and scripts',
    blurb: 'rig exec and rig decide in a pipeline: the GitHub Action, exit codes, shell recipes, ready-made workflows, and how the action compares with other agents\' actions.',
    pages: [
      { slug: 'ci', source: 'docs/ci.md' },
      { slug: 'recipes', source: 'docs/recipes.md' },
      { slug: 'examples', source: 'examples/README.md' },
      { slug: 'compare', source: 'docs/compare.md' },
    ],
  },
  {
    title: 'Reference',
    blurb: 'The tools and result, modes and approvals, rig in other agents, the exit codes, the JSON events and rig decide.',
    pages: [
      { slug: 'tools', source: 'docs/tools.md' },
      { slug: 'modes', source: 'docs/modes.md' },
      { slug: 'agents', source: 'docs/agents.md' },
      { slug: 'reference', source: 'docs/reference.md' },
    ],
  },
];

/** Markdown under docs/ that is not a page here, and why. A link to it goes to GitHub; any other
 *  file under docs/ must be in NAV or here, so a new doc is never left off the site unnoticed. */
export const UNLISTED: Record<string, string> = {
};

/** The index at /docs. */
export const INDEX = {
  title: 'Rig CLI docs',
  description:
    'How to run rig in your terminal, connect it to an editor, or use it in scripts and CI: setup, tools, modes and exit codes.',
};
