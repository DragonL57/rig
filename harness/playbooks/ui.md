---
version: 1
---

# UI

The general interface rules. They apply to every product and every style; the project's token file, component library, and style guide hold its actual colours, fonts, spacing, and components. Read this before writing or editing a screen, component, page, or interface copy. The `apple-design` skill is out of scope in rig v1; on an Apple-platform surface apply these rules, and mark HIG-dependent judgments UNVERIFIED.

## Where a rule comes from

1. The project's recorded decisions: a token, a component, a style guide entry, or a choice its owner recorded. Report against them first. A raw value belongs in the token file that defines it; in a component it is still a finding.
2. The HIG, on an Apple-platform surface, when the `apple-design` skill is available; unavailable in rig v1.
3. These rules as the floor everywhere, including an Apple-platform surface.

An unchosen default that breaks a rule here is a `must-fix`. A deliberate recorded project choice that differs is a `user decision` with its options and costs; only the owner can waive it.

## The gates

- Purpose test: before keeping a technique, say in one sentence what it does for this product and this user. A technique with no sentence goes.
- Convergence test: when the same technique appears on unrelated screens for no reason, it is a default, not a decision.
- Default test: a choice a model would make from the prompt with no product direction is the median default; replace it or record the product reason that keeps it.
- One deliberate departure: name the choice on the screen that comes from this product's brand, content, or audience and not from the median default.
- Co-occurrence test: three or more defaults from these rules on one screen without a recorded project decision read as generated; remove them or record the decision.
- Any-product test on copy: when a headline or button could sit in another product unchanged, rewrite it.
- Do not waive a rule here because the screen looks polished.

## Colour and surfaces

- A neutral base, one brand accent, and fixed status colours: success, warning, danger.
- Name a token by its job, not its hue: action-primary, surface, surface-muted, text, text-muted, border, danger, success.
- Colour carries meaning: the accent appears once or twice per screen.
- Depth comes from surface steps and hairlines.
- A neutral base dominates with the brand accent at the key moment; no four muted colours at equal visual weight.
- No emerald or cream fallback palette when purple is avoided; no terracotta-and-cream editorial pairing without a recorded brand choice.
- No neon colour on near-black unless a recorded dark developer-tool identity calls for it; the coloured glow and neon border ban stays.
- No dark-only theme without a recorded brand reason; otherwise both appearances are part of the deliverable.
- No background grid, dot grid, graph paper, or blueprint lines without a recorded product reason.
- No frosted glass without a real layering problem; backdrop blur appears on at most two surfaces, never the nav, cards, modal, and sidebar at once.
- No indigo, purple-to-blue, blue-to-cyan, violet-to-pink, or rainbow gradient on a background, card, button, or active nav item.
- No gradient text in a heading, number, or logo.
- No coloured glow, neon border, radial wash, or blurred blob behind content.
- No glass card with a white inner highlight and a coloured shadow.
- Three text roles from one neutral ramp, not five near-identical grey tints.
- No raw hex value in a component; use a token.
- Nothing highlighted everywhere.

## Typography

- One or two families and two or three weights: a display face with character against a workhorse body face.
- A type scale with a role for each size and clear steps, never eight near-identical sizes.
- Sentence case for headings, buttons, and labels; no Title Case reflex.
- One number format everywhere, with tabular figures for aligned numbers.
- Body text at 16px or larger, contrast at 4.5:1 or better, line length under about 75 characters.
- Muted or grey text stays at 4.5:1 or better, on a phone in daylight too.
- No default sans on both headings and body, with headings that are only bigger and bolder body text.
- No weight 800 or 900 headings; build hierarchy from size and colour.
- No negative letter spacing on small text.
- No italic for emphasis; use weight or colour.
- No Inter, Geist, Space Grotesk, or Instrument Serif without a recorded brand reason; the default roster is not a choice.
- No oversized italic serif hero headline or lone italic serif accent word outside a recorded editorial brief.
- No crushed letter spacing on display type; keep tracking inside the typeface's designed range.
- No monospace body copy or large monospace headings as a technical costume; monospace is for code, data, and terminal output.
- No forced line breaks or balanced wrapping on body copy; set the measure and let text wrap.
- No single leading on every role; body has room to read, headings sit tighter.
- No text shadow or glow on headings.

## Spacing and layout

- One spacing scale (4, 8, 12, 16, 24, 32, 48, 64). Every gap comes from it.
- Smaller gaps inside a group, larger gaps between groups.
- Density matches the surface: tight for a tool or dashboard, generous for a landing page.
- One primary action per screen, obvious, with a clear first thing to read.
- No arbitrary values such as `mt-[13px]` or `h-[31px]`.
- No uneven row heights, gaps, or sibling-card padding in one list.
- No identical airy gap on every section, and no large gap above a section with cramped space below it.
- No three identical cards in a row, no symmetry as the only move.
- No default hero: a centred eyebrow pill, oversized centred headline, gradient primary "Get Started" plus ghost secondary pair, and gradient orb behind it. A centred hero takes a different shape.
- No template landing waterfall in fixed order: hero, logo wall, three feature cards, testimonial carousel, stats row, pricing, FAQ, footer CTA. Cut or reorder sections to fit the product's story.
- No bento grid as the escape from three cards; use it only when the content genuinely has different sizes.
- No three-tier pricing with a middle "Most popular" badge by reflex; show the real tiers and highlight a tier only when the product calls for it.
- No three-step "How it works" with numbered round icons unless the process really has three steps; show the real process shape.
- No default dashboard shell of sidebar, top bar, four stat cards, chart, and table before naming the screen's job; lead with the decision the user comes to make.
- No alternating coloured section bands or full-width background stripes to separate every block; group with spacing and type.
- No single page-width container on every section when a narrower measure or full bleed serves the content.
- No generic four-column footer; link only the groups the product has.
- No equal weight on every action, and no centring everything with no place to look first.

## Components, radius, elevation

- Every screen comes from one component library; reuse an existing component before creating one.
- Radius follows component size, from one radius system.
- A button reads as a button, distinct from a card.
- One filled primary button per task.
- No second component library in one product.
- No oversized default corner on every box, and no single large radius on every card, input, button, and image; radius varies by element.
- No soft drop-shadow on everything to fake depth.
- No full pill on every element.
- No modal inside a modal; decide the flow.
- No new button, input, card, or badge variant when one exists.
- No card inside a card, and no stack of section border, group border, shadowed card, and tinted icon tile around one item; one container layer per group.
- Override the component library's default theme tokens; untouched shadcn or library defaults are a tell.
- No hairline border paired with a wide diffuse shadow on the same card; commit to one edge treatment.
- No decorative left-edge colour strip on an ordinary card; a left-edge strip belongs to semantic alerts only.
- Every nav item and control performs its real action; no dead destination and no placebo control that only flashes a toast. Label an unfinished control "Coming soon" or remove it.
- Use one name for one destination across navigation, heading, URL, and empty state; no second path to the same screen without a distinct job.
- Match the interruption to the consequence: inline for a recoverable error, confirmation only for an irreversible or high-impact action, and undo in place for a reversible one.
- No decorative eyebrow pill, capsule badge, or status dot above a heading unless it marks a real state; drop a label or subtitle the headline already says.

## States

Design and ship every state of every list, form, and data view: empty, loading, error, success, no permission, too much data, too little data, stale data, partial data.

- An empty state says what to do next, not just that there is nothing.
- Loading uses a skeleton for a predictable layout, a spinner only for a short action. Loading names what it is loading.
- An error state says what happened, why, and what the user can do, scoped to the field where it can be.
- Exercise a 200-character name, zero items, a 10,000-row table, and a 50-item list.
- No resting state alone: hover, focus, disabled, loading, empty, and error all exist.
- No list or table with rows only and no empty state, sort, or filter.
- Long and short content do not break the layout.
- No empty spinner where a skeleton belongs.
- No "No data available" with a decorative illustration or bare spinner; first-run, no-results, and permission-denied states read differently, and a permission-denied state names who can grant access.
- Show only the actions the current role can use.
- Keep the typed value when validation fails and move focus to the first invalid field; no error before the user types or leaves a field.
- A long-running action shows real stage or progress and stays cancellable or navigable; no fake progress bar and no blocking spinner for a multi-step job.
- Label generated content, show the input or source it came from, and let the user edit or reject it.
- A control shows its busy or pressed state when its action starts.
- A skeleton reserves the layout the loaded content will occupy.
- An optimistic update reconciles with the server and rolls back visibly on failure; no false success.

## Copy

- A specific verb on each button: "Send invoice", "Create project"; no "Click here", "Learn more", or decorative arrow on every action.
- A headline that says what the product does and for whom.
- An error message names what failed and the fix; no "Oops", blame, or apology.
- The product's own nouns, the words its users use.
- No hype words: supercharge, seamless, unlock, magic, revolutionize, game-changing, AI-powered.
- No greeting headline, exclamation mark, or "!!".
- No change without a reference: "+12%" becomes "+12% vs last month".
- No filler that passes the any-product test unchanged (for example, "Build faster. Ship smarter.").
- No placeholder data in production: Lorem ipsum, User Name, john@example.com, $123,456.
- No unverifiable claim (10,000+ teams, 10x faster) and no invented trust content: logo walls, testimonials, client names, avatars, ratings, stats, or activity feeds from people who do not exist. Leave the section out until real named evidence exists.
- No helper text under every field whether it needs one or not.
- A page or section ends on its last concrete fact; no closing aphorism.
- No decorative 01/02/03 numbering.
- No botsplaining or leaked design notes; do not explain what the user can see or leave layout instructions in interface copy.
- No repeated label, placeholder, and helper text saying the same thing; one label per field.
- A chart title states the question the chart answers; label series directly instead of a legend where possible and cut reading instructions.
- A success message names what changed without cheer.

## Icons and imagery

- One icon set, one stroke weight, one size per role.
- An icon explains something, and carries a text label or an aria-label.
- Show the real product: real screenshots of the real UI.
- No emoji as a feature icon, section icon, nav icon, label, status, or decoration.
- No stock icon metaphors: sparkle or glow for AI, zap for fast, shield for secure, or the same five Lucide icons across unrelated concepts; pick the icon that names the specific meaning or use none.
- No stock robot, glowing brain, circuit line, glossy 3D blob, orb, or nebula for anything AI.
- No text, fake button, or fake logo baked into an image.
- No decorative visual on every section.
- No fake terminal window or macOS traffic-light dots as hero art unless a developer tool shows its real output.
- No stock illustration with no connection to the product; prefer real photography or commissioned art when the image matters.
- Generated imagery is not a default; reject warm yellow cast, waxy or poreless skin, garbled background text, and malformed hands.

## Motion

- Transitions at 150-400ms with one ease-out curve and a small set of durations; controls do not each animate on their own schedule.
- Animate transform and opacity only.
- Do not animate for decoration; animate only to explain a change.
- No `transition-all`, hover scale jump on a card, bounce or elastic easing (including bouncy springs on simple UI), or elements flying in on load.
- No animation of width, height, top, or left.
- No pulse, ping, or breathe on something that is not live.
- Honour `prefers-reduced-motion`.
- No same fade-up-on-scroll on every block.
- No count-up on every stat, infinite logo marquee, scroll-jacking, parallax stacks, cursor follower, auto-rotating carousel, or tilt on hover as decoration.

## Accessibility

- 4.5:1 for body text, 3:1 for a UI component and for large text.
- Every interactive element is keyboard-reachable and operable, with a visible `:focus-visible` ring.
- Every field has a real label; a placeholder is not a label.
- Headings run h1 to h2 to h3, with no skip.
- A toast, modal, or error that appears on its own is announced with an ARIA live region.
- Tap targets are 44px or larger, the main action within reach.
- No focus ring removed without a replacement.
- No status by colour alone; add a word or an icon.
- No icon button without a label.
- Use native elements and landmarks before ARIA; no clickable div or span.
- Moving focus into a dialog, returning it to the trigger on close, and trapping focus inside an open modal are part of every dialog.
- Every informative image has alt text that states its point; decorative images have empty alt.
- No horizontal page scroll at 390px or 200% zoom; content reflows without clipping.

## Design-system discipline

- The project's decisions (brief, tokens, type scale, components, states, bans, and each recorded exception) live in one file the agent reads every session.
- A raw hex value and an arbitrary value fail the build: a lint rule, not a prose request.
- The real components are the easiest thing to reach: a component registry, or the design tool's structured export.
- One human owner decides whether a new pattern joins the system.
- No three versions of the same rules for three tools.
- No new component or token without the owner's decision.
- No session starts from the internet's average; point it at the system first.

## Delivery gate

Before calling a screen done, check it at 390px and 1440px, in light and dark, with real data, empty data, and an error.

- Squint test: does the hierarchy survive a blur?
- Five-second test: can a user tell what this is and what to do?
- A screen that looks fine at one width with perfect data is not done.
- Trading a made decision for a default to move faster is the defect.
- Default audit: name the median defaults left on the screen and the recorded product decision behind each; name the one deliberate departure.
- Every control and nav destination in scope performs its real action or is labelled "Coming soon".
- A prototype or placeholder screen labels its placeholder data where the user can see it.
