---
version: 1
name: verify-app
description: Gives a reviewer a screenshot and a measured check instead of a diff. Use when a change touches a feature in the target app's feature map, when the user asks whether something works in the running app, or when a delegated change needs runtime evidence.
---

# Runtime verification

Two artifacts, both project-local:

- **The feature map**, `verify/features.tsv`, one row per user-visible feature: the name a person would say, the URL or command that reaches it, the selector that proves it is there, and the check that proves it works.
- **The driver**, `verify/drive.py`, which turns one row into a JSON result: reached, measured, screenshot path.

## Steps

1. **Find or create the map.** Look for `verify/features.tsv` in the target repository. When it is absent, create it from the template below with only the features the change touches; do not map the whole app.
2. **Run the driver against the changed feature.**
   ```bash
   python3 verify/drive.py --feature "<name>" --base-url http://localhost:3000
   ```
   It exits 0 when the feature was reached and its check passed, 1 when it was reached and failed, and 2 when it could not be reached.
3. **Attach the result to the reviewer brief** under `Existing evidence:`, with the screenshot path. The reviewer judges the artifact; it does not re-drive the app.
4. **When the change adds a feature, add its row in the same change.** A feature with no row cannot be verified.

## The map format

Tab-separated, one header row, comments with `#`:

```
name	path	ready_selector	check
chat-compose	/chat	[data-testid=composer]	text:Send
settings-models	/settings/models	[data-testid=model-list]	count>=1
launch-time	/	[data-testid=app-root]	perf:domContentLoaded<2500
```

`check` is one of:

- `text:<string>`: the page contains this text.
- `count>=<n>`: the selector matches at least n elements.
- `perf:<metric><<ms>`: a Performance API metric is under the bound, which is the startup-time case.
- `attr:<selector>@<name>=<value>`: an attribute holds a value.

Anything the driver cannot express belongs in a project test, not in this file.

## The driver

Copy `{{RIG_HOME}}/skills/verify-app/assets/drive.py` into the repository. When the project's browser differs, edit only `BROWSER_CMD`.

```bash
mkdir -p verify && cp {{RIG_HOME}}/skills/verify-app/assets/drive.py verify/drive.py
printf '# name\tpath\tready_selector\tcheck\n' > verify/features.tsv
```

## Do not

- Route rendered-UI verification and screenshots through another session or skill; this driver is the one repeatable numeric gate.
- Do not put a feature in the map that the driver cannot reach without seeding data. Seed it in `verify/drive.py` so the check stays one command.
- Do not let the map drift from the app: a row whose selector no longer matches is a broken check, and the driver reports it as exit 2 rather than a pass.

## When the app cannot run here

When the app cannot run here, say so in one line and fall back to the diff-only review.
