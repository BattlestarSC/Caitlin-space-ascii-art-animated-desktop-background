# Builds the Plasma wallpaper package: compiles the shader and copies the
# static fallback image. Requires `qsb` (Qt Shader Tools).
QSB ?= $(shell command -v qsb 2>/dev/null || echo /usr/lib/qt6/bin/qsb)
PKG := com.github.battlestarsc.quasarearth
FALLBACK := ../../quasar-ascii-earth/rendered/quasar-earth-moon.png

all: $(PKG)/contents/shaders/ascii.frag.qsb $(PKG)/contents/images/quasar-earth-moon.png

$(PKG)/contents/shaders/ascii.frag.qsb: $(PKG)/contents/shaders/ascii.frag
	$(QSB) --glsl "300es,150,330" --hlsl 50 --msl 12 -o $@ $<

$(PKG)/contents/images/quasar-earth-moon.png: $(FALLBACK)
	install -Dm 0644 $< $@

clean:
	rm -f $(PKG)/contents/shaders/ascii.frag.qsb $(PKG)/contents/images/quasar-earth-moon.png

.PHONY: all clean
