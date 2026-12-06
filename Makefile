# animated-space-background build and install. Distro packages call:
#   make build            (cargo build --release; add CARGO_FLAGS=--frozen --offline)
#   make install DESTDIR=... PREFIX=/usr
# Split installs: install-core install-gnome install-plasma install-hyprland

PREFIX     ?= /usr
BINDIR     ?= $(PREFIX)/bin
DATADIR    ?= $(PREFIX)/share
SYSCONFDIR ?= /etc
USERUNITDIR ?= $(PREFIX)/lib/systemd/user
DOCDIR     ?= $(DATADIR)/doc/animated-space-background
MANDIR     ?= $(DATADIR)/man
CARGO      ?= cargo
CARGO_FLAGS ?= --locked
QSB        ?= $(firstword $(wildcard /usr/lib/qt6/bin/qsb /usr/lib64/qt6/bin/qsb /usr/libexec/qt6/qsb) qsb)
INSTALL    ?= install

GNOME_UUID := animated-space-background@battlestarsc.github.io
PLASMA_ID  := com.github.battlestarsc.animatedspacebackground
PLASMA_SRC := integrations/plasma/$(PLASMA_ID)

all: build plasma

build:
	$(CARGO) build --release $(CARGO_FLAGS)

test:
	$(CARGO) test --release $(CARGO_FLAGS)

plasma:
	$(MAKE) -C integrations/plasma QSB=$(QSB)

install: install-core install-gnome install-plasma install-hyprland

install-core:
	$(INSTALL) -Dm0755 target/release/animated-space-background $(DESTDIR)$(BINDIR)/animated-space-background
	$(INSTALL) -Dm0644 integrations/xdg/animated-space-background.desktop $(DESTDIR)$(SYSCONFDIR)/xdg/autostart/animated-space-background.desktop
	$(INSTALL) -Dm0644 integrations/systemd/animated-space-background.service $(DESTDIR)$(USERUNITDIR)/animated-space-background.service
	$(INSTALL) -Dm0644 integrations/systemd/animated-space-background-clouds.service $(DESTDIR)$(USERUNITDIR)/animated-space-background-clouds.service
	$(INSTALL) -Dm0644 integrations/systemd/animated-space-background-clouds.timer $(DESTDIR)$(USERUNITDIR)/animated-space-background-clouds.timer
	$(INSTALL) -Dm0644 integrations/systemd/animated-space-background-flares.service $(DESTDIR)$(USERUNITDIR)/animated-space-background-flares.service
	$(INSTALL) -Dm0644 integrations/systemd/animated-space-background-flares.timer $(DESTDIR)$(USERUNITDIR)/animated-space-background-flares.timer
	$(INSTALL) -Dm0644 README.md $(DESTDIR)$(DOCDIR)/README.md
	$(INSTALL) -Dm0644 docs/config.example.toml $(DESTDIR)$(DOCDIR)/config.example.toml
	$(INSTALL) -Dm0644 docs/TESTING.md $(DESTDIR)$(DOCDIR)/TESTING.md
	$(INSTALL) -Dm0644 quasar-ascii-earth/SOURCES.txt $(DESTDIR)$(DOCDIR)/SOURCES.txt
	$(INSTALL) -Dm0644 THIRD-PARTY-NOTICES $(DESTDIR)$(DOCDIR)/THIRD-PARTY-NOTICES
	$(INSTALL) -dm0755 $(DESTDIR)$(DOCDIR)/setup
	$(INSTALL) -m0644 docs/setup/*.md $(DESTDIR)$(DOCDIR)/setup/
	$(INSTALL) -Dm0644 docs/man/animated-space-background.1 $(DESTDIR)$(MANDIR)/man1/animated-space-background.1
	$(INSTALL) -Dm0644 docs/man/animated-space-background-config.5 $(DESTDIR)$(MANDIR)/man5/animated-space-background-config.5
	$(INSTALL) -Dm0644 docs/man/animated-space-background-setup.7 $(DESTDIR)$(MANDIR)/man7/animated-space-background-setup.7

install-gnome:
	$(INSTALL) -Dm0644 integrations/gnome-shell/$(GNOME_UUID)/metadata.json $(DESTDIR)$(DATADIR)/gnome-shell/extensions/$(GNOME_UUID)/metadata.json
	$(INSTALL) -Dm0644 integrations/gnome-shell/$(GNOME_UUID)/extension.js $(DESTDIR)$(DATADIR)/gnome-shell/extensions/$(GNOME_UUID)/extension.js

install-plasma: plasma
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/metadata.json $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/metadata.json
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/ui/main.qml $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/ui/main.qml
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/ui/AsciiView.qml $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/ui/AsciiView.qml
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/shaders/ascii.frag.qsb $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/shaders/ascii.frag.qsb
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/images/fallback.png $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/images/fallback.png

install-hyprland:
	$(INSTALL) -dm0755 $(DESTDIR)$(DATADIR)/animated-space-background/hyprland
	$(INSTALL) -m0644 integrations/hyprland/* $(DESTDIR)$(DATADIR)/animated-space-background/hyprland/

# Lint the man pages (needs mandoc; CI runs this).
lint-man:
	mandoc -Tlint -W warning docs/man/animated-space-background.1 docs/man/animated-space-background-config.5 docs/man/animated-space-background-setup.7

clean:
	$(CARGO) clean
	$(MAKE) -C integrations/plasma clean

.PHONY: all build test plasma install install-core install-gnome install-plasma install-hyprland lint-man clean
