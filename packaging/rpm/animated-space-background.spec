# animated-space-background RPM for Enterprise Linux 9/10 (RHEL, AlmaLinux, Rocky, CentOS
# Stream, Oracle Linux) and Fedora. Source0 is produced by
# packaging/make-release-tarball.sh (includes vendored crates; builds offline).
#
# Build:  rpmbuild -ba --define "_sourcedir $PWD/dist" packaging/rpm/animated-space-background.spec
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

Name:           animated-space-background
Version:        0.1.1
Release:        1%{?dist}
Summary:        Animated ASCII space wallpaper: a blue ringed planet in the Quasar palette
# Program, docs and derived data: CC0-1.0. Bundled data: Natural Earth (public
# domain), NASA imagery (NASA media guidelines; not copyrighted in the US).
# Vendored crates compiled in: MIT, MIT OR Apache-2.0, Zlib, Unicode-3.0, and
# gethostname (via x11rb) Apache-2.0 only; EL9's bundled FreeType: FTL.
# See THIRD-PARTY-NOTICES.
%if 0%{?rhel} && 0%{?rhel} < 10
License:        CC0-1.0 AND MIT AND (MIT OR Apache-2.0) AND Apache-2.0 AND Unicode-3.0 AND Zlib AND FTL
%else
License:        CC0-1.0 AND MIT AND (MIT OR Apache-2.0) AND Apache-2.0 AND Unicode-3.0 AND Zlib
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
animated-space-background draws a slowly turning blue ringed planet in
printable ASCII, in the Quasar palette: drifting gas bands and storms,
rings, moons, occasional comets, an optional 1952 ring station with a
docking ferry, and aurorae after real solar flares. It is CPU-rendered with
per-cell damage tracking and idles when not visible. Linux Mint Cinnamon
(X11 or Wayland), Hyprland and other wlroots compositors are supported
directly, including hyprlock backgrounds and an hypridle screensaver; GNOME
and KDE Plasma use the -gnome and -plasma subpackages. HDR outputs get
optional highlights via wp_color_management_v1. Run `animated-space-background enable` once per user.

%if %{with gnome}
%package gnome
Summary:        GNOME Shell extension for the animated-space-background wallpaper
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Requires:       gnome-shell >= 47

%description gnome
GNOME Shell 47-50 extension showing the animated-space-background animation on the
desktop, in the overview and on the lock screen.
%endif

%if %{with plasma}
%package plasma
Summary:        KDE Plasma 6 wallpaper plugin for animated-space-background
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Requires:       plasma-workspace >= 6

%description plasma
Plasma 6 wallpaper plugin (desktop and lock screen) that draws the
animated-space-background animation on the GPU from the daemon's character grid.
%endif

%package hyprland
Summary:        Hyprland, hyprlock and hypridle examples for animated-space-background
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Suggests:       hyprlock
Suggests:       hypridle

%description hyprland
Example configuration snippets for running animated-space-background under Hyprland,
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
%{buildroot}%{_bindir}/animated-space-background --version

%post
%systemd_user_post animated-space-background.service animated-space-background-clouds.timer animated-space-background-flares.timer

%preun
%systemd_user_preun animated-space-background.service animated-space-background-clouds.timer animated-space-background-flares.timer

%files
%license LICENSE
%doc %{_docdir}/%{name}/README.md
%doc %{_docdir}/%{name}/config.example.toml
%doc %{_docdir}/%{name}/TESTING.md
%doc %{_docdir}/%{name}/SOURCES.txt
%doc %{_docdir}/%{name}/THIRD-PARTY-NOTICES
%doc %{_docdir}/%{name}/setup/
%{_mandir}/man1/animated-space-background.1*
%{_mandir}/man5/animated-space-background-config.5*
%{_mandir}/man7/animated-space-background-setup.7*
%{_bindir}/animated-space-background
%config(noreplace) %{_sysconfdir}/xdg/autostart/animated-space-background.desktop
%{_userunitdir}/animated-space-background.service
%{_userunitdir}/animated-space-background-clouds.service
%{_userunitdir}/animated-space-background-clouds.timer
%{_userunitdir}/animated-space-background-flares.service
%{_userunitdir}/animated-space-background-flares.timer

%if %{with gnome}
%files gnome
%{_datadir}/gnome-shell/extensions/animated-space-background@battlestarsc.github.io/
%endif

%if %{with plasma}
%files plasma
%{_datadir}/plasma/wallpapers/com.github.battlestarsc.animatedspacebackground/
%endif

%files hyprland
%{_datadir}/animated-space-background/hyprland/

%changelog
* Sun Dec 06 2026 Animated Space Background packagers - 0.1.1-1
- KDE Plasma 6: the wallpaper no longer stays on the static picture when the
  plugin starts before the daemon (at login, right after enable).
- Cinnamon (X11): follow monitor layout changes made after start.
- enable asks about the ring station on every desktop; a running wallpaper
  follows the answer at once. The daemon that enable starts logs to
  daemon.log.

* Sun Dec 06 2026 Animated Space Background packagers - 0.1.0-1
- First release, forked from quasar-earth 0.2.7 and released under CC0-1.0: a blue
  ringed planet with moons, comets, an optional von Braun station with a
  docking ferry, and aurorae from NASA DONKI solar-flare data.
- Linux Mint Cinnamon: X11 presenter, layer-shell on Wayland, interactive
  enable. Gentoo packaging dropped.
