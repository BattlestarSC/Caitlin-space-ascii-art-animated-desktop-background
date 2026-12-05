# Quasar — Theme Colors and Design Objectives

## Purpose

Use this document as the shared design specification when building or theming applications, desktop components, menus, dashboards, and tools for the Quasar setup. Preserve the palette and visual identity across frameworks. Adapt implementation to the platform; do not substitute another named theme because it looks similar.

The palette below is the established Quasar palette. Semantic assignments and unspecified design details below are defaults for consistent future components, not claims that every existing application already implements them.

## Visual identity

A dark, restrained, space-inspired desktop: charcoal backgrounds with a subtle purple cast, soft off-white text, and selective pastel accents. The result should feel cohesive, readable, precise, and comfortable for prolonged technical work.

The Earth-and-Moon artwork provides the celestial reference. Application interfaces should complement it through color and restraint; planets, stars, ASCII art, and space illustrations are not required inside ordinary controls.

## Canonical palette

Use these exact sRGB hex values as the source tokens.

| Token | Hex | Intended role |
|---|---|---|
| `crust` | `#0F0E14` | Deepest background; recessed regions |
| `mantle` | `#14131A` | Secondary background; sidebars and shell regions |
| `base` | `#191820` | Main application background |
| `surface0` | `#23212C` | Cards, menus, popovers, and input surfaces |
| `surface1` | `#2C2B38` | Hover surfaces and raised controls |
| `border` | `#3F3D50` | Subtle separators and decorative outlines |
| `muted` | `#9D99AD` | Tertiary text and subdued metadata |
| `subtext` | `#BAB6C6` | Secondary text and supporting labels |
| `text` | `#E4E0E9` | Default readable foreground |
| `bright` | `#F3F1F6` | Strong emphasis and prominent headings |
| `rose` | `#FD8DA8` | Errors and destructive-action emphasis |
| `orange` | `#F69C56` | Caution and secondary warm emphasis |
| `yellow` | `#DCCD77` | Warnings and pending states |
| `green` | `#A6DA64` | Success, healthy, and connected states |
| `cyan` | `#78D3E3` | Information and secondary cool emphasis |
| `blue` | `#88AFFD` | Links and interactive emphasis |
| `purple` | `#BEA0FE` | Primary identity accent, selection, and focus |
| `pink` | `#FB89CD` | Optional secondary decorative accent |

## Default semantic assignments

| UI role | Default treatment |
|---|---|
| Page / application canvas | `base` background, `text` foreground |
| Sidebar / secondary chrome | `mantle` background |
| Popover / dialog / card | `surface0` background with subtle `border` outline |
| Input | `surface0`, `text`, distinct visible focus indicator |
| Hovered neutral control | `surface1` background |
| Primary action | `purple` fill with `crust` text |
| Selected item | `surface1` background with `purple` indicator |
| Keyboard focus | Clearly visible `purple` outline |
| Link | `blue`, with an additional cue where needed |
| Success / connected | `green` plus text or an icon |
| Warning / pending | `yellow` plus text or an icon |
| Error / destructive action | `rose` plus explicit labeling |
| Information | `cyan` |

Use accents sparingly. A normal screen should be predominantly neutral; semantic states may introduce additional accents. Use dark foregrounds on light pastel fills. Do not assume white text will be readable on an accent-colored button.

## Design objectives

### Readability and hierarchy

- Establish hierarchy through spacing, typography, and surface levels before introducing more colors.
- Keep normal text comfortably readable. Target at least 4.5:1 contrast for normal text and 3:1 for large text and essential non-text indicators; verify actual rendered combinations, including transparency.
- The subtle `border` token is not sufficient by itself for every essential control boundary. Strengthen important boundaries or use an additional clear indicator when necessary.
- Never encode status through color alone. Include understandable labels, shapes, or icons.
- Use a readable UI font and a monospaced font for code and aligned numerical data. No specific font family is mandated by this specification.

### Stable, responsive layout

- Support both approximately 1080p laptop displays and 4K external displays, including fractional scaling and mixed-monitor use.
- Use logical layout units and responsive constraints. Do not assume physical resolution equals available UI space.
- Keep centered elements geometrically centered when adjacent text changes width. Reserve appropriate space for changing metrics and use tabular numerals where available.
- Avoid accidental multi-row bars, clipped controls, and layouts that depend on a single monitor width. Collapse lower-priority information deliberately when space is limited.
- Constrain popovers and their inner content to available screen space. Long device names should wrap or ellipsize; lists should scroll vertically within a bounded area rather than grow horizontally off-screen.

### Consistent components and interaction

- Use consistent padding, control heights, alignment, corner treatment, and icon containers across related components.
- Match the optical size of icons as well as their nominal size. Preserve aspect ratios and recognizable application branding; do not stretch logos or substitute unrelated glyphs.
- Prefer one coherent icon family for generic actions, with consistent stroke weight.
- Provide visible hover, focus, active, selected, disabled, loading, and error states.
- Desktop quick controls, such as audio and Bluetooth selectors, should open anchored dropdowns/popovers with useful controls and status. A separate settings application may be offered as a secondary action.
- Favor compact, information-rich layouts with enough breathing room to remain legible. Avoid oversized decorative cards and unnecessarily large empty regions.
- Keep motion subtle and functional, and respect reduced-motion preferences.

### Cohesion and portability

- Carry the same colors and component treatment into menus, tooltips, dialogs, scrollbars, and empty/error states—not only the main window.
- Prefer solid surfaces. Transparency, blur, gradients, and shadows are optional enhancements; readability and layout must work without them.
- Use the target toolkit's supported styling features. Provide an appropriate fallback when an effect is unavailable.
- Preserve platform usability: keyboard navigation, focus visibility, text selection, and standard interaction conventions.
- Keep theme tokens centralized. Derive hover or translucent variants from the canonical palette rather than introducing arbitrary new colors.

## Acceptance criteria for AI-generated work

Before considering a component finished, verify that:

1. Its colors map to this palette and its semantic states remain understandable.
2. Its text and controls remain legible on every surface used.
3. It handles narrow layouts, long labels, fractional scaling, and changing values without overflow or unstable alignment.
4. Icons have consistent visible size and spacing.
5. Menus and dialogs look like part of the same application and stay within the display bounds.
6. Keyboard focus and interaction states are visible.
7. Decorative effects do not interfere with usability or depend on unsupported toolkit features.

When a project has no existing geometry or typography standard, choose a small, consistent set of values and document it as an implementation choice. Do not invent historical Quasar requirements for unspecified details.
