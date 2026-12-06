# CLAUDE.md

@AGENTS.md

`AGENTS.md` (imported above) is the single source of project goals, invariants, commands and conventions. Edit it, not this file, when project rules change, so other agents see the same rules.

## Claude Code specifics

- **Before declaring work done:**
  - Run `cargo fmt --check`, `cargo clippy --release --all-targets --locked -- -D warnings` and `cargo test --release --locked`.
  - Run the parity check from AGENTS.md §4 if rendering code (`scene/`, `palette.rs`, `noise.rs`, `geo.rs`, `font.rs`, `raster.rs`, `export.rs`, `pyrand.rs`) changed.
  - Run `tools/ci-plasma-check.sh` if `gridexport.rs`, the export role in `wayland/` or `integrations/plasma/` changed.
  - Run `tools/ci-kde-check.sh` if `kde.rs`, `kconfig.rs` or the KDE paths in `setup.rs` changed. `--system` writes to `/etc`, so use it only in a throwaway container.
  - If `concept/concept.py` changed, re-render (`python3 -I concept/concept.py --out <dir>`), look at the output yourself, and refresh the committed contact sheet and crops in `docs/concept/`. The concept is judged by eye: don't describe a render you haven't viewed.
  - Run `tools/ci-gnome-check.sh` if `gnome.rs`, the GDM code in `kde.rs`, the GNOME paths in `setup.rs`/`session.rs` or the extension's `metadata.json` changed. It needs dbus-daemon, dconf and GNOME's schemas (the CI step lists the packages); `--system` likewise only in a throwaway container (Docker `ubuntu:24.04` works).
- **CI is the authority.**
  - After pushing, confirm the GitHub Actions run for that commit is green, through the GitHub tools. Then report it, with the run link. Work-branch pushes run CI only through their PR (pushes to `main` run it directly); without a PR, say that CI has not run.
  - The repository is public, so standard runners are free, but a run takes ~20 minutes: run every check locally first and batch commits.
  - If a job fails, read its log before changing anything, and state the root cause.
- **Workflow edits:**
  - Lint with `actionlint`.
  - In a reusable workflow, `github.event_name` is the *caller's* event. Gate on inputs instead.
- **Things only the owner may decide:**
  - Merging PRs, cutting or deleting releases and tags, cancelling or dispatching workflow runs.
  - Changing the licence, dropping a supported platform, enabling live (non-private) lock-screen mode by default.
  - In this fork also (AGENTS.md §9): the project name (decided: `animated-space-background`), the Mint version and session strategy (X11 or Wayland), keeping or dropping the inherited GNOME/KDE/Hyprland support, removing Earth-only features, and changes to the approved scene's composition (concept B plus the station).
  - Ask first.
- **Don't open a PR unless asked.** Push to the working branch and offer one.
- **Local package builds** need containers. In this cloud environment Docker needs `--network host` with the proxy CA. Some distro mirrors may be blocked, so fall back to CI for RPM/deb verification.
- **Untestable here:** real compositors (including Cinnamon/Muffin on X11 or Wayland, and cinnamon-screensaver), HDR panels, SELinux enforcing desktops. Say so explicitly rather than implying coverage.
