# quasar-earth build and install. Distro packages call:
#   make build            (cargo build --release; add CARGO_FLAGS=--frozen --offline)
#   make install DESTDIR=... PREFIX=/usr
# Split installs: install-core install-gnome install-plasma install-hyprland

PREFIX     ?= /usr
BINDIR     ?= $(PREFIX)/bin
DATADIR    ?= $(PREFIX)/share
SYSCONFDIR ?= /etc
USERUNITDIR ?= $(PREFIX)/lib/systemd/user
DOCDIR     ?= $(DATADIR)/doc/quasar-earth
MANDIR     ?= $(DATADIR)/man
CARGO      ?= cargo
CARGO_FLAGS ?= --locked
QSB        ?= $(firstword $(wildcard /usr/lib/qt6/bin/qsb /usr/lib64/qt6/bin/qsb /usr/libexec/qt6/qsb) qsb)
INSTALL    ?= install

GNOME_UUID := quasar-earth@battlestarsc.github.io
PLASMA_ID  := com.github.battlestarsc.quasarearth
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
	$(INSTALL) -Dm0755 target/release/quasar-earth $(DESTDIR)$(BINDIR)/quasar-earth
	$(INSTALL) -Dm0644 integrations/xdg/quasar-earth.desktop $(DESTDIR)$(SYSCONFDIR)/xdg/autostart/quasar-earth.desktop
	$(INSTALL) -Dm0644 integrations/systemd/quasar-earth.service $(DESTDIR)$(USERUNITDIR)/quasar-earth.service
	$(INSTALL) -Dm0644 integrations/systemd/quasar-earth-clouds.service $(DESTDIR)$(USERUNITDIR)/quasar-earth-clouds.service
	$(INSTALL) -Dm0644 integrations/systemd/quasar-earth-clouds.timer $(DESTDIR)$(USERUNITDIR)/quasar-earth-clouds.timer
	$(INSTALL) -Dm0644 integrations/systemd/quasar-earth-flares.service $(DESTDIR)$(USERUNITDIR)/quasar-earth-flares.service
	$(INSTALL) -Dm0644 integrations/systemd/quasar-earth-flares.timer $(DESTDIR)$(USERUNITDIR)/quasar-earth-flares.timer
	$(INSTALL) -Dm0644 README.md $(DESTDIR)$(DOCDIR)/README.md
	$(INSTALL) -Dm0644 docs/config.example.toml $(DESTDIR)$(DOCDIR)/config.example.toml
	$(INSTALL) -Dm0644 docs/TESTING.md $(DESTDIR)$(DOCDIR)/TESTING.md
	$(INSTALL) -Dm0644 quasar-ascii-earth/SOURCES.txt $(DESTDIR)$(DOCDIR)/SOURCES.txt
	$(INSTALL) -dm0755 $(DESTDIR)$(DOCDIR)/setup
	$(INSTALL) -m0644 docs/setup/*.md $(DESTDIR)$(DOCDIR)/setup/
	$(INSTALL) -Dm0644 docs/man/quasar-earth.1 $(DESTDIR)$(MANDIR)/man1/quasar-earth.1
	$(INSTALL) -Dm0644 docs/man/quasar-earth-config.5 $(DESTDIR)$(MANDIR)/man5/quasar-earth-config.5
	$(INSTALL) -Dm0644 docs/man/quasar-earth-setup.7 $(DESTDIR)$(MANDIR)/man7/quasar-earth-setup.7

install-gnome:
	$(INSTALL) -Dm0644 integrations/gnome-shell/$(GNOME_UUID)/metadata.json $(DESTDIR)$(DATADIR)/gnome-shell/extensions/$(GNOME_UUID)/metadata.json
	$(INSTALL) -Dm0644 integrations/gnome-shell/$(GNOME_UUID)/extension.js $(DESTDIR)$(DATADIR)/gnome-shell/extensions/$(GNOME_UUID)/extension.js

install-plasma: plasma
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/metadata.json $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/metadata.json
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/ui/main.qml $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/ui/main.qml
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/ui/AsciiView.qml $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/ui/AsciiView.qml
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/shaders/ascii.frag.qsb $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/shaders/ascii.frag.qsb
	$(INSTALL) -Dm0644 $(PLASMA_SRC)/contents/images/quasar-earth-moon.png $(DESTDIR)$(DATADIR)/plasma/wallpapers/$(PLASMA_ID)/contents/images/quasar-earth-moon.png

install-hyprland:
	$(INSTALL) -dm0755 $(DESTDIR)$(DATADIR)/quasar-earth/hyprland
	$(INSTALL) -m0644 integrations/hyprland/* $(DESTDIR)$(DATADIR)/quasar-earth/hyprland/

# Lint the man pages (needs mandoc; CI runs this).
lint-man:
	mandoc -Tlint -W warning docs/man/quasar-earth.1 docs/man/quasar-earth-config.5 docs/man/quasar-earth-setup.7

clean:
	$(CARGO) clean
	$(MAKE) -C integrations/plasma clean

.PHONY: all build test plasma install install-core install-gnome install-plasma install-hyprland lint-man clean
