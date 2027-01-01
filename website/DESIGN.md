# Veysh Documentation Design System

- **Direction:** Precision Systems Terminal — drawn directly from the Veysh emblem's physical materials (`assets/logo.ansi`): slate-steel bevel (`#58606d`), obsidian navy interior (`#181b1f`), crisp chevron off-white (`#f6f8fa`), and glowing amber-orange cursor (`#ed970f`).
- **Fonts:** `IBM Plex Sans` (UI and prose) and `JetBrains Mono` (code blocks, prompts, terminal hero, tabular benchmark figures).
- **Palette Tokens:**
  - Light: canvas `#f7f8fa`, surface `#ffffff`, ink `#181b1f`, muted `#4e5663`, border `#dde1e7`, accent `#a85d00` (AA contrast on light), cursor `#ed970f`.
  - Dark: canvas `#0f1216`, surface `#181b1f`, ink `#f1f3f6`, muted `#98a2b3`, border `#272d36`, accent `#f2a62b` (AA contrast on dark), slate `#58606d`.
- **One memorable element:** Interactive `TerminalHero.vue` switching between Install, Workspace (`veysh.toml`), and Script (`.vey`) sessions with a working copy button.
- **Motion:** Transitions respond only to user interaction (tab switch, copy feedback, hover). `prefers-reduced-motion: reduce` disables all transitions.
- **Footer:** Theme-aware `by Kershell` logo (`kershell-logo.png` / `kershell-logo-dark.png`) linking to `https://github.com/kershell`.
