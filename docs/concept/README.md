# Scene concepts: the blue ringed planet

Status: **decided** on 2026-12-05: concept **B plus the station**, implemented in `src/scene/planet.rs` (see the [README](../../README.md) preview and AGENTS.md §1). These renders and the questions below are kept as the design record; questions 1–7 are answered by that decision and by the built scene, question 8 (lock-screen area) is still open.

![contact sheet](contact-sheet.png)

*Top left: A (hero). Top right: B (close). Bottom left: C (A plus station). Bottom right: D (station close-up). Each is 3840×2160 with 426×127 cells, downscaled 4× here.*

1:1 details: [planet limb and rings](detail-a-limb-rings.png), [station](detail-c-station.png).

## How they are made

`concept/concept.py` reuses `quasar-ascii-earth/generate.py`'s method without changes:

- **Grid and font:** DejaVu Sans Mono Bold at 14 px on a 3840×2160 `crust` canvas, which gives 9×17 px cells and a 426×127 grid.
- **Shading:** each cell is shaded first, then mapped to **one** glyph of `" .,:;-~=+*oxX%#@"` by density and to **one** colour mixed only from Quasar tokens (quantized to multiples of 3, as upstream).
- **Rendering:** the PNG is `ImageDraw.text` calls only.
- **Lighting:** a parallel sun, Lambert^0.6, a faint purple night side and the cyan scattering rim, with the same formulas as the Earth.
- **What is modelled:**
  - an oblate planet (flattening 0.08);
  - Saturn's ring radii (C, B, Cassini Division, A, Encke Gap, F; the gaps are widened so they survive the cell grid);
  - ring opacity from optical depth and viewing angle;
  - the planet's shadow on the rings and the rings' shadow on the planet;
  - moon shadows on the planet and moons eclipsed by the planet;
  - a comet tail pointing away from the sun, with a straight blue ion tail and a curved warm dust tail.
- **Station:** a signed-distance model of the 1952 von Braun wheel (torus, three spokes, hub, mast, flat solar-mirror ring; dark inner band and window ports as in Bonestell's painting), supersampled 3×5 per cell for coverage.

To regenerate (deterministic; about 4 s per image):

```bash
python3 -I concept/concept.py --out output/concept           # all four
python3 -I concept/concept.py --out output/concept --only b  # one
```

The variants are plain dictionaries at the bottom of the script, so changing a tilt, a colour or a moon is a one-line edit.

## The four concepts

| | What it tests | Key parameters |
|---|---|---|
| **A, hero** | The brief as stated: the planet near the centre, rings spanning ~85 % of the width, four moons, one comet, the original sun direction | planet radius 0.30·H, ring tilt 21°, roll −13°, warm rings |
| **B, close** | Cropped and dramatic: the planet low left, the rings sweeping off to the upper right, side light, so the planet's shadow cuts the rings | radius 0.50·H, tilt 13°, roll +17°, icy rings, two moons |
| **C, station** | A plus the optional wheel station against open sky | station radius 0.30 planet radii (~45 columns) |
| **D, station close-up** | The station at large scale over the planet's limb (the painting's framing), to judge the model | station radius ~0.25·H, no rings |

## Questions for the owner

1. **Composition.** A (whole system visible), B (close crop), or something between them? "Most of the display" fits both. A keeps the rings legible; B makes the planet itself dominant.
2. **Ring tilt.** About 21° (A: open, an "eye" shape) or about 13° (B: flatter, more cinematic)? Should the tilt also drift slowly, like Saturn's seasons, compressed? That passes through edge-on, where the rings almost vanish for a while.
3. **Ring tint.** Warm (A, from `subtext` + `yellow`, Saturn-like against the blue) or icy (B, from `text` + `cyan`, monochrome cool)?
4. **Moons.** How many (2–4), and which kinds? A shows icy, hazy orange, cratered grey and two-tone. Their sizes are exaggerated for legibility; at true scale they would be 1–2 cells.
5. **Comets.** Proposed cadence: one every ~2–4 h of screen time, each crossing in ~3–5 min, deterministic in time (a pure function of `t`, as the upstream visitors are). Bigger and brighter, or as faint as in A?
6. **Station** (behind a flag). It is legible against open sky at ≥ ~0.3 planet radii (C). An earlier test at 0.2 radii in front of the planet and rings turned into noise. So: should its orbit keep it mostly against the sky, or may it cross the disk? And at what size?
7. **Time dilation** (proposal, to be tuned in motion previews):
   - planet spin of 60–90 min, so the storm crosses the disk in ~30–45 min, near the Earth's apparent speed upstream;
   - inner moon 30–60 min per orbit, outer moons 3–8 h;
   - the sun swing as upstream.
8. **Lock screen.** With the planet taking most of the display there is no free column for the clock and password field. The upstream guard (x 58–84 %) doesn't fit, and cinnamon-screensaver's layout isn't known yet. Should we reserve nothing, or keep moons and the station out of a central box?

## Known flaws in these renders

They don't affect the decisions above, but don't mistake them for intent.

- The outer A ring breaks into dash glyphs (`-=-`) at the ring ends, where it is foreshortened. The real renderer needs per-cell supersampling of the ring, or a lower ring-grain amplitude.
- The comet is small and patchy at 9×17 px cells; tail widths need a minimum of about one cell.
- C's station touches the outer ring at its lower edge.
- Moons are not shadowed by the rings, and the planet's night side gets no ringshine.
