QUASAR ASCII EARTH + MOON
One-shot lock-screen artwork generator

The finished image is rendered/quasar-earth-moon.png: 3840 x 2160, RGB,
rendered at native resolution. It is ready to use without running Python.

WHAT IS INCLUDED

  generate.py          Inspectable Python source; standard library + Pillow.
  data/                Bundled Earth polygons and lunar surface map.
  hyprlock.conf        Optional companion using your existing Quasar controls.
  SOURCES.txt          Data sources, credits, and limitations.
  SHA256SUMS           Content checksums for the files in this bundle.
  rendered/
    quasar-earth-moon.png    Finished 4K image.
    quasar-earth-moon.html   Colored text in a browser; no JavaScript or network.
    quasar-earth-moon.ansi   24-bit ANSI-colored text for a capable terminal.
    quasar-earth-moon.txt    Plain ASCII character grid.
    quasar-earth-moon.json   Character/color grid and rendering metadata.

The PNG has 426 columns x 127 rows of character cells, using DejaVu Sans Mono
Bold at 14 pixels. Every visible symbol is printable 7-bit ASCII. Spaces and
a uniform #0F0E14 background make up the negative space. There are no Unicode
block/Braille characters, bitmap textures, painted planets, gradients, or
composited photographic layers in the final PNG. Normal font antialiasing is
used at glyph edges. The only final drawing operation is ImageDraw.text.

The HTML preserves the colored character grid and cell dimensions. It uses
an installed DejaVu Sans Mono font with a monospace fallback; browser font
rasterization can differ from Pillow. Zoom out to fit the 3840-pixel canvas.
For the ANSI export, use a truecolor terminal at least 426 columns wide:

  less -R rendered/quasar-earth-moon.ansi

The PNG is the authoritative finished appearance. The JSON records the font
SHA-256, Pillow version, palette, character rows, per-cell colors, geometry,
seed and lighting. Exact pixel reproduction requires the same font and font
rendering environment; the character/color data itself is saved explicitly.

COLOR AND COMPOSITION

Space is exactly Quasar crust #0F0E14. Oceans use Quasar blue #88AFFD and
cyan #78D3E3. Land uses green #A6DA64, with yellow #DCCD77 / orange #F69C56
in schematic desert regions. Clouds use text #E4E0E9. The Moon uses Quasar
grays tinted with purple #BEA0FE. Stars use restrained Quasar accents.
Shading uses darker mixtures of these colors; there is no independent palette.

Earth is on the left, with an Atlantic-facing view centered at 30 degrees
west, 20 degrees north. The Moon sits above right. The area around 70% of the
screen width is reserved for the actual clock, date and password field; no
fake lock controls or permanent text are baked into the artwork.

GEOMETRY AND LIMITS

Earth's coastlines and major lakes come from Natural Earth 1:110m polygons.
Each character cell is projected onto a sphere and mapped to longitude and
latitude. This gives consistent foreshortening and recognizable continents.
Small islands and fine coastline details are limited by the source scale and
character grid. Terrain colors are schematic, not a satellite land-cover map.

Clouds are deterministic procedural patterns, not observed weather. The Moon
samples NASA's 2019 CGI Moon Kit map for mare/highland markings. The map is
converted to grayscale and recolored; it is never pasted into the output.

Both spheres use the same directional light in camera coordinates, producing
consistent bright upper-left sides and dark right limbs. Shading, faint night
visibility, and the ASCII atmosphere are artistic approximations. Crater relief
and physically accurate scattering are not modeled. The composition is not
an observation of a particular date. The Moon/Earth radius ratio is about
0.273, but their placement and apparent separation are decorative.

RUN IT YOURSELF (OPTIONAL)

Python 3.10+ and Pillow are required. The run is offline; input data is bundled.
The generator does not install packages, contact a server, change system
configuration, or start a background service. It writes only the five named
outputs to --output-dir. It can call fc-match to locate an installed font.

On your AlmaLinux system, check the system Python first:

  /usr/bin/python3 -c 'from PIL import Image; print(Image.__version__)'

If that reports a missing PIL module, the distro package name to request is:

  sudo dnf install python3-pillow

From the extracted quasar-ascii-earth directory:

  /usr/bin/python3 generate.py --output-dir output

The default output directory differs from rendered/, so the supplied image
is preserved. Existing named outputs are refused unless you pass --force.
No custom wheel, pip install, installer script, or additional daemon is needed.

Options:

  --longitude -30 --latitude 20     Change the Earth view, degrees east/north.
  --cloud-amount 0.8                Procedural cloud coverage, from 0 to 1.
  --seed 20261111                   Repeatable clouds, detail and stars.
  --font /path/to/monospace.ttf     Choose an existing monospaced font.
  --font-size 14                   Glyph size; changes the text grid density.
  --width 3840 --height 2160        Native output pixel dimensions.

Example with a more Americas-centered view and fewer clouds:

  /usr/bin/python3 generate.py --output-dir americas \
    --longitude -65 --latitude 15 --cloud-amount 0.55

To produce a separate native 1920 x 1200 image for a 16:10 panel:

  /usr/bin/python3 generate.py --output-dir panel-16x10 \
    --width 1920 --height 1200 --font-size 10

The supplied 16:9 4K image is designed for your external display. A different
monitor aspect ratio can require cropping or a separate native render; no
single image can fill all aspect ratios unchanged. This generator does not
change your desktop wallpaper daemon or its scaling configuration.

OPTIONAL HYPRLOCK INTEGRATION

Nothing has been applied to your running laptop. These are manual steps for
when you want to use the image. From the extracted directory:

  mkdir -p "$HOME/.local/share/backgrounds"
  install --backup=numbered -m 0644 \
    rendered/quasar-earth-moon.png \
    "$HOME/.local/share/backgrounds/quasar-earth-moon.png"

The supplied hyprlock.conf is based on your existing Quasar config. It points
to ~/.local/share/backgrounds/quasar-earth-moon.png, disables blur
and image adjustments, and changes each label/input horizontal position to
20% relative to centered alignment (70% across the monitor).

Review it before replacing your current config, especially if you have made
other local edits. You can instead merge only its background block and three
position changes. To install the reviewed companion with a numbered backup:

  quasar_config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
  mkdir -p "$quasar_config_home/hypr"
  install --backup=numbered -m 0600 \
    hyprlock.conf "$quasar_config_home/hypr/hyprlock.conf"

This config takes effect the next time Hyprlock starts. There is no reason to
restart or reload Hyprland for these image/config changes. No lock is triggered
by the generator or the commands above. Existing account-password/PAM behavior
is retained by the companion. It has not been runtime-tested on your laptop.

Review the image at 100% zoom to judge the actual ASCII glyphs. Downscaled
previews necessarily merge fine strokes and can look darker than native 4K.

