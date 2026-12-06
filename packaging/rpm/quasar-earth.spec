# quasar-earth RPM for Enterprise Linux 9/10 (RHEL, AlmaLinux, Rocky, CentOS
# Stream, Oracle Linux) and Fedora. Source0 is produced by
# packaging/make-release-tarball.sh (includes vendored crates; builds offline).
#
# Build:  rpmbuild -ba --define "_sourcedir $PWD/dist" packaging/rpm/quasar-earth.spec
# Plasma subpackage needs Plasma 6 (EPEL on EL) and Qt Shader Tools (qsb);
# the GNOME subpackage needs GNOME Shell >= 47 (EL10, Fedora 41+).

%if 0%{?rhel} && 0%{?rhel} < 10
%bcond_with gnome
%else
%bcond_without gnome
%endif
%bcond_without plasma
# EL9 ships FreeType 2.10; the freetype-sys crate needs >= 2.13, so build the
# vendored FreeType 2.13 into the binary there. (It then does not receive EL9
# FreeType updates; it only rasterises the system DejaVu font unless `font =`
# in the user's config points elsewhere.)
%if 0%{?rhel} && 0%{?rhel} < 10
%global cargo_features --features bundled-freetype
%else
%global cargo_features %{nil}
%endif
# Qt Shader Tools compiler (qt6-qtshadertools-devel); override with --define.
%{!?qsb: %global qsb %{_libdir}/qt6/bin/qsb}

Name:           quasar-earth
Version:        0.2.7
Release:        1%{?dist}
Summary:        Animated ASCII Earth and Moon wallpaper in the Quasar palette
# Program: MIT. Bundled data: Natural Earth (public domain), NASA SVS CGI Moon
# Kit imagery (NASA media guidelines). Vendored crates: MIT/Apache-2.0/Zlib/
# Unicode-3.0, and gethostname (via x11rb) Apache-2.0 only; EL9's bundled
# FreeType: FTL.
%if 0%{?rhel} && 0%{?rhel} < 10
License:        MIT AND (MIT OR Apache-2.0) AND Apache-2.0 AND Unicode-3.0 AND Zlib AND FTL
%else
License:        MIT AND (MIT OR Apache-2.0) AND Apache-2.0 AND Unicode-3.0 AND Zlib
%endif
URL:            https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background
Source0:        %{name}-%{version}.tar.xz
ExclusiveArch:  x86_64

BuildRequires:  cargo >= 1.80
BuildRequires:  rust >= 1.80
BuildRequires:  gcc
BuildRequires:  make
%if 0%{?rhel} && 0%{?rhel} < 10
BuildRequires:  zlib-devel
%else
BuildRequires:  pkgconfig(freetype2)
%endif
BuildRequires:  systemd-rpm-macros
# Tests render text, so the font must be present at build time too.
BuildRequires:  dejavu-sans-mono-fonts
%if %{with plasma}
BuildRequires:  qt6-qtshadertools-devel
%endif
Requires:       dejavu-sans-mono-fonts
# `fetch-clouds` (real cloud cover for mode = "real") downloads with curl.
Recommends:     curl
# `enable`/`disable` on GNOME read and write settings with dconf/gsettings;
# on KDE they reload kscreenlocker/PowerDevil with dbus-send.
Recommends:     dconf
Recommends:     glib2
Recommends:     dbus-tools

%description
quasar-earth renders the Quasar ASCII Earth-and-Moon artwork as a slowly
moving wallpaper: an ISS-like orbit turns the Earth and sweeps the
terminator, the Moon passes in front of and behind the Earth, faint stars
twinkle and the Milky Way drifts past. It is CPU-rendered with per-cell
damage tracking and idles when not visible. Hyprland and other wlroots
compositors are supported directly (wlr-layer-shell), including hyprlock
backgrounds and an hypridle screensaver; GNOME and KDE Plasma use the
-gnome and -plasma subpackages. HDR outputs get optional highlights via
wp_color_management_v1. Run `quasar-earth enable` once per user.

%if %{with gnome}
%package gnome
Summary:        GNOME Shell extension for the quasar-earth wallpaper
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Requires:       gnome-shell >= 47

%description gnome
GNOME Shell 47-50 extension showing the quasar-earth animation on the
desktop, in the overview and on the lock screen.
%endif

%if %{with plasma}
%package plasma
Summary:        KDE Plasma 6 wallpaper plugin for quasar-earth
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Requires:       plasma-workspace >= 6

%description plasma
Plasma 6 wallpaper plugin (desktop and lock screen) that draws the
quasar-earth animation on the GPU from the daemon's character grid.
%endif

%package hyprland
Summary:        Hyprland, hyprlock and hypridle examples for quasar-earth
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Suggests:       hyprlock
Suggests:       hypridle

%description hyprland
Example configuration snippets for running quasar-earth under Hyprland,
as the hyprlock background and as an hypridle screensaver.

%prep
%autosetup -p1

%build
export CARGO_HOME=%{_builddir}/cargo-home
# Keep line tables so rpm can split -debuginfo/-debugsource; rpm strips.
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
export CARGO_PROFILE_RELEASE_STRIP=none
%make_build build CARGO_FLAGS="--frozen --offline %{cargo_features}"
%if %{with plasma}
make plasma QSB=%{qsb}
%endif

%install
make install-core install-hyprland DESTDIR=%{buildroot} PREFIX=%{_prefix} \
    USERUNITDIR=%{_userunitdir} SYSCONFDIR=%{_sysconfdir} MANDIR=%{_mandir}
%if %{with gnome}
make install-gnome DESTDIR=%{buildroot} PREFIX=%{_prefix}
%endif
%if %{with plasma}
make install-plasma DESTDIR=%{buildroot} PREFIX=%{_prefix} QSB=%{qsb}
%endif

%check
export CARGO_HOME=%{_builddir}/cargo-home
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
export CARGO_PROFILE_RELEASE_STRIP=none
cargo test --release --frozen --offline %{cargo_features}
%{buildroot}%{_bindir}/quasar-earth --version

%post
%systemd_user_post quasar-earth.service quasar-earth-clouds.timer quasar-earth-flares.timer

%preun
%systemd_user_preun quasar-earth.service quasar-earth-clouds.timer quasar-earth-flares.timer

%files
%license LICENSE
%doc %{_docdir}/%{name}/README.md
%doc %{_docdir}/%{name}/config.example.toml
%doc %{_docdir}/%{name}/TESTING.md
%doc %{_docdir}/%{name}/SOURCES.txt
%doc %{_docdir}/%{name}/setup/
%{_mandir}/man1/quasar-earth.1*
%{_mandir}/man5/quasar-earth-config.5*
%{_mandir}/man7/quasar-earth-setup.7*
%{_bindir}/quasar-earth
%config(noreplace) %{_sysconfdir}/xdg/autostart/quasar-earth.desktop
%{_userunitdir}/quasar-earth.service
%{_userunitdir}/quasar-earth-clouds.service
%{_userunitdir}/quasar-earth-clouds.timer
%{_userunitdir}/quasar-earth-flares.service
%{_userunitdir}/quasar-earth-flares.timer

%if %{with gnome}
%files gnome
%{_datadir}/gnome-shell/extensions/quasar-earth@battlestarsc.github.io/
%endif

%if %{with plasma}
%files plasma
%{_datadir}/plasma/wallpapers/com.github.battlestarsc.quasarearth/
%endif

%files hyprland
%{_datadir}/quasar-earth/hyprland/

%changelog
* Sat Dec 05 2026 Quasar Earth packagers - 0.2.7-1
- Full GNOME (40-50) and Plasma 5 setup: idle chain, still or extension, backups and merging restore; GDM login screen (opt-in); 'greeter' replaces 'kde-greeter' (alias kept)

* Sat Dec 05 2026 Quasar Earth packagers - 0.2.6-1
- KDE Plasma 6: enable/disable set up the desktop, lock screen idle chain and login screen, with backups and a merging restore
- Plasma: wallpaper no longer freezes after an in-session daemon restart; font_scale reloads update the plugin's atlas

* Thu Dec 03 2026 Quasar Earth packagers - 0.2.5-1
- Publishes the 0.2.2 to 0.2.4 changes (man pages, visitors); none of
  them was released as packages
- tools/bump-version.sh sets every version site; cargo test checks
  that they agree

* Thu Dec 03 2026 Quasar Earth packagers - 0.2.3-1
- Very rarely, a small piece of space history crosses the sky
  ([scene] visitors = false turns it off)
- Includes the 0.2.2 man pages (0.2.2 was not released)

* Wed Dec 02 2026 Quasar Earth packagers - 0.2.2-1
- Man pages: quasar-earth(1), quasar-earth-config(5), quasar-earth-setup(7);
  cargo test checks they cover every command, option and config key

* Wed Dec 02 2026 Quasar Earth packagers - 0.2.1-1
- hyprlock: adaptive lock-screen refresh ([lock]): a new frame every
  second on mains power at low load, every 10 s otherwise; check
  --hyprlock reports the decision and flags a stale reload_time
- Docs: rewritten README and guides; new upgrading and troubleshooting
  pages

* Tue Dec 01 2026 Quasar Earth packagers - 0.2.0-1
- Real mode (opt-in): real sun and day/night, real Moon phase, city
  lights and moonlight on the night side, real cloud cover from NOAA via
  the opt-in hourly quasar-earth-clouds.timer
- enable asks which version to set up; quasar-earth mode switches it
- hyprlock: one background block for every monitor
- Debian: user units are no longer enabled for every user

* Sun Nov 29 2026 Quasar Earth packagers - 0.1.1-1
- hyprlock: one background block for every monitor (no display names);
  frame --size auto; check --hyprlock diagnostics
- Release workflow fixes; MIT licence; privacy cleanup

* Wed Nov 25 2026 Quasar Earth packagers - 0.1.0-1
- Initial package
