# Installing animated-space-background

**Requirements:**

- x86_64.
- A Wayland session with one of: GNOME 47–50, KDE Plasma 6, Hyprland, or another wlroots compositor. Older GNOME and Plasma get a static image.
- DejaVu fonts and FreeType. The packages pull these in.

**Contents**

1. [Packages](#1-packages)
2. [Install a release](#2-install-a-release) (recommended)
3. [Build the packages yourself](#3-build-the-packages-yourself)
4. (Gentoo: dropped in this fork)
5. [From source, any distribution](#5-from-source-any-distribution)
6. [After installing](#6-after-installing)
7. [Uninstall](#7-uninstall)
8. [Publishing a release (maintainers)](#8-publishing-a-release-maintainers)

---

## 1. Packages

**Debian, Ubuntu, Linux Mint: one package.** `animated-space-background` holds everything: the program (with both its Wayland and X11 presenters), man pages, the XDG autostart entry, the optional systemd user units (wallpaper, cloud and solar-flare downloads), the GNOME Shell 47–50 extension, the Plasma 6 wallpaper plugin and the Hyprland / hyprlock / hypridle examples (`/usr/share/animated-space-background/hyprland/`). Install it, then run `animated-space-background enable` in your desktop session: it asks its questions and sets up what your session needs (on Cinnamon: the X11 version on X11, the layer-shell daemon on Wayland). The Plasma plugin needs Qt 6 QML modules that Plasma 6 normally has; they are listed as Suggests.

**EL (RPM):** still split:

| Package | Contents | Install when |
|---|---|---|
| `animated-space-background` | the program, man pages, XDG autostart entry, optional systemd user units, docs | always |
| `animated-space-background-hyprland` | Hyprland / hyprlock / hypridle examples in `/usr/share/animated-space-background/hyprland/` | Hyprland, other wlroots compositors |
| `animated-space-background-plasma` | Plasma 6 wallpaper plugin | KDE Plasma 6 |
| `animated-space-background-gnome` | GNOME Shell 47–50 extension | GNOME 47+ |

Installing a package changes nothing for anyone until a user runs `animated-space-background enable` (or selects the Plasma wallpaper). No user units are enabled, and nothing uses the network.

## 2. Install a release

Every [release](https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background/releases) has these files, all built and install-tested by CI:

| Distribution | Files |
|---|---|
| EL 9 (RHEL, AlmaLinux, Rocky, Oracle) | `animated-space-background-<ver>-1.el9.x86_64.rpm`, `-hyprland`, `-plasma` (`.noarch.rpm`) |
| EL 10 (also CentOS Stream 10) | `animated-space-background-<ver>-1.el10.x86_64.rpm`, `-hyprland`, `-plasma`, `-gnome` |
| Ubuntu 26.04, Linux Mint 23 | `animated-space-background_<ver>-1_ubuntu-26.04_amd64.deb` |
| Ubuntu 24.04, Linux Mint 22.x | `animated-space-background_<ver>-1_ubuntu-24.04_amd64.deb` (GNOME 46 and Plasma 5 get the static fallback; the extension and plugin files are present but unused there) |
| Debian 13 | `animated-space-background_<ver>-1_debian-13_amd64.deb` |
| any | `animated-space-background-<ver>.tar.xz` (source with vendored crates, builds offline), `SHA256SUMS` |

Download the package for your distribution (EL: the main package and the one for your desktop) into an empty directory, then verify:

```bash
sha256sum --ignore-missing -c SHA256SUMS
```

You can also download from the command line, here for 0.1.1 on Ubuntu 26.04 / Mint 23:

```bash
VER=0.1.1 DIST=ubuntu-26.04
base=https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background/releases/download/v$VER
curl -L -O "$base/animated-space-background_${VER}-1_${DIST}_amd64.deb" \
        -O "$base/SHA256SUMS"
```

### EL 9 / 10

```bash
sudo dnf install ./animated-space-background-*.rpm
```

- **KDE Plasma 6** comes from **EPEL**. Enable it before installing `-plasma`:
  - `sudo dnf install epel-release`;
  - also `sudo dnf config-manager --set-enabled crb` (on RHEL: `subscription-manager repos --enable codeready-builder-for-rhel-$(rpm -E %rhel)-x86_64-rpms`).
- **GNOME:** EL 10 ships GNOME 47 and gets the extension. EL 9 ships GNOME 40 and gets a refreshed still, so there is no `-gnome` RPM for EL 9. On both, `animated-space-background enable` also sets the idle chain with backups; the GDM login screen (`enable --greeter`) works on EL 10 only.
- **Hyprland** is not part of EL or EPEL. Third-party COPR repositories have it; this project does not vet or endorse them.
- **SELinux** (enforcing, targeted or MLS) needs no extra steps and no policy module. To verify that there are no denials, see [TESTING.md](../TESTING.md#selinux-el-910).

### Debian 13 / Ubuntu 24.04+ / Linux Mint 22–23

```bash
sudo apt install ./animated-space-background_*.deb
animated-space-background enable        # in your desktop session, as yourself
```

`apt` needs the `./` to treat the argument as a file. On KDE Plasma 6, the plugin needs `qml6-module-qtquick`, `qml6-module-qtcore` and `qml6-module-qt-labs-folderlistmodel`. Plasma normally has the first two; `sudo apt install qml6-module-qt-labs-folderlistmodel` if `animated-space-background check` or the wallpaper dialog complains.

| Release | GNOME / Plasma | Result |
|---|---|---|
| Ubuntu 26.04, Debian 13, Mint 23 | GNOME 50 / 48, Plasma 6, Cinnamon 6.8 | full animation everywhere |
| Linux Mint 22.x | Cinnamon 6.6 | animated on X11 (the X11 version); Wayland Cinnamon there is experimental (falls back to the X11 version through XWayland) |
| Ubuntu 24.04 | GNOME 46, Plasma 5.27 | refreshed stills on GNOME and Plasma, with the same `enable` setup (idle chain, login screen, backups); Hyprland and other wlroots compositors fully supported |

`curl` is a recommended dependency of both the RPM and deb packages. Only real mode's opt-in cloud download uses it. `dconf`, the glib tools and `dbus-send` are recommended too (`dconf-cli`, `libglib2.0-bin`, `dbus-bin`; EL: `dconf`, `glib2`, `dbus-tools`): `enable` and `disable` use them on GNOME and KDE. Default GNOME and KDE installs already have them.

## 3. Build the packages yourself

Build from a release tarball or from a checkout. Either way, the result is the same packages CI attaches to releases. Builds of any commit, not only releases, are also attached to its CI run as artifacts named `animated-space-background-rpm-almalinux-10`, `animated-space-background-deb-ubuntu-26.04` and so on. Find them under the Actions tab → the run → *Artifacts*. Downloading them needs a GitHub login, and they are kept 90 days.

### RPMs (EL 9 / 10)

```bash
# Repositories: CRB (build dependencies) and EPEL (Plasma 6)
sudo dnf install -y dnf-plugins-core epel-release   # RHEL: install EPEL from its release RPM
sudo dnf config-manager --set-enabled crb           # RHEL: subscription-manager repos --enable codeready-builder-for-rhel-$(rpm -E %rhel)-x86_64-rpms

sudo dnf install -y git xz rpm-build cargo rust gcc make pkgconf-pkg-config freetype-devel \
    systemd-rpm-macros dejavu-sans-mono-fonts qt6-qtshadertools-devel

git clone https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background.git
cd Caitlin-space-ascii-art-animated-desktop-background
packaging/make-release-tarball.sh dist             # source + vendored crates (needs network once)
rpmbuild -bb --define "_sourcedir $PWD/dist" packaging/rpm/animated-space-background.spec   # offline

ls ~/rpmbuild/RPMS/*/animated-space-background*.rpm
```

- On **EL9** the spec builds a bundled FreeType 2.13, because EL9's 2.10 is too old for the FreeType binding. It also skips the GNOME subpackage.
- `--without plasma` skips the Plasma plugin and its `qt6-qtshadertools-devel` build dependency.
- `sudo dnf builddep packaging/rpm/animated-space-background.spec` installs the build dependencies in one step.

### Debs (Debian 13, Ubuntu 24.04+)

```bash
sudo apt install -y git xz-utils build-essential dpkg-dev debhelper pkgconf libfreetype-dev \
    fonts-dejavu-core qt6-shader-baker
sudo apt install -y cargo rustc              # Debian 13, Ubuntu 25.04+
sudo apt install -y cargo-1.80 rustc-1.80    # Ubuntu 24.04: its default rustc is too old

git clone https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background.git
cd Caitlin-space-ascii-art-animated-desktop-background
packaging/build-deb.sh dist                  # Ubuntu 24.04: CARGO=cargo-1.80 packaging/build-deb.sh dist
ls dist/*.deb
```

## 4. Gentoo

Not supported in this fork. The upstream project's ebuilds were deliberately not carried over.

## 5. From source, any distribution

Needs Rust ≥ 1.80, FreeType ≥ 2.13 and pkgconf. The Plasma plugin also needs `qsb` from Qt Shader Tools.

```bash
git clone https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background.git
cd Caitlin-space-ascii-art-animated-desktop-background
make                         # cargo build --release + the Plasma shader (needs qsb)
sudo make install            # PREFIX=/usr by default; or PREFIX=/usr/local
```

- **FreeType older than 2.13:** the FreeType binding refuses it at build time. Build the vendored FreeType into the binary instead with `make CARGO_FLAGS="--locked --features bundled-freetype"`.
- **Partial installs:** `sudo make install-core install-hyprland` skips Plasma, so no `qsb` is needed. Add `install-gnome` or `install-plasma` as appropriate.
- **Try it without installing:**

  ```bash
  cargo build --release --locked
  ./target/release/animated-space-background term      # in a 24-bit colour terminal
  ./target/release/animated-space-background run       # as the wallpaper (Hyprland / wlroots)
  ```

## 6. After installing

1. Check the installation, in a terminal inside your desktop session:

   ```bash
   animated-space-background --version
   animated-space-background check       # font, runtime dir, which mode `run` uses in this session, self-test render
   animated-space-background outputs     # monitors as animated-space-background sees them
   ```

2. **GNOME only:** log out and back in once. GNOME Shell discovers newly installed extensions only at login.
3. **Every user** who wants the wallpaper runs this once:

   ```bash
   animated-space-background enable
   ```

   In a terminal, it asks which version to set up: classic, the original stylised scene, or [real](real-mode.md). `animated-space-background mode` switches later.
4. Follow the guide for your desktop: [Hyprland](hyprland.md), [KDE Plasma](kde.md), [GNOME](gnome.md), [other compositors](other-wlroots.md).

Upgrading later? See [upgrading.md](upgrading.md).

## 7. Uninstall

First, **as each user** who enabled it:

```bash
animated-space-background disable
```

This step reverts the desktop setting and stops the wallpaper. On Hyprland, it also leaves harmless stub files, so `require` and `source` lines can't break your config ([Hyprland §14](hyprland.md#14-roll-back--uninstall)).

Then remove the packages: EL or Debian/Ubuntu respectively.

```bash
sudo dnf remove 'animated-space-background*'
```

```bash
sudo apt remove animated-space-background
```


A `make install` has no uninstall target. Delete the files it copied; the `install-*` targets in the `Makefile` list them.

Your settings stay in `~/.config/animated-space-background/`. Rendered frames and the cloud map stay in `~/.local/share/animated-space-background/` and `~/.cache/animated-space-background/`. Delete these directories if you like.

## 8. Publishing a release (maintainers)

The `Release` workflow (`.github/workflows/release.yml`) attaches the packages. It starts in any of these ways:

| How | What happens |
|---|---|
| `git tag -a v0.1.1 -m "animated-space-background 0.1.1" && git push origin v0.1.1` | The workflow creates the release with the files and install notes. |
| GitHub web UI → *Releases* → *Draft a new release* → new tag `v0.1.1` → *Publish* | The release appears at once with only GitHub's automatic "Source code" archives. The tag push starts the workflow, and the packages, tarball and `SHA256SUMS` are added about 7 minutes later. Your title and text are kept; the install table is added below them. |
| *Actions* → *Release* → *Run workflow*, with **Use workflow from** set to the tag (*Tags* → `v0.1.1`) | Rebuilds and re-attaches the files for an existing tag, replacing files with the same names. Use it if a run failed or the files were deleted. Starting it from a branch is refused, because the tests must come from the tagged commit. |

Rules:

- A release always starts from a **tag**. Merging to `main` releases nothing. *Run workflow* with **Use workflow from** left at `main` fails at once in *Tag matches Cargo.toml* ("run Release from a tag"), by design: push the tag instead.
- Bump the version everywhere **before** tagging, in a PR: `tools/bump-version.sh X.Y.Z "changelog line"` changes every file that carries it ([AGENTS.md §5](../../AGENTS.md#version-bump-checklist-all-must-match-before-tagging)). Don't edit only `Cargo.toml`: `Cargo.lock` must change with it, or every build fails. The workflow refuses a tag that does not match the tagged commit's `Cargo.toml`.
- Nothing is uploaded unless every CI job passes for the tagged commit: build, tests, parity, and install tests on every distribution.
- If *immutable releases* is turned on in the repository settings, a release published from the web UI can no longer receive files. Push the tag instead, or create the release as a **draft** in the web UI and publish it after the files appear.
