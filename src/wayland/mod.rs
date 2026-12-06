//! Wayland presenter: one surface per output, CPU-rendered into wl_shm
//! buffers with exact partial repaint and per-cell damage.
//!
//! Roles:
//! - `Layer`: wlr-layer-shell background layer (Hyprland, sway, river, niri,
//!   other wlroots-style compositors).
//! - `Window`: plain xdg_toplevel per output, adopted and placed as a desktop
//!   window by the GNOME Shell extension (GNOME has no layer shell).
//!
//! Pacing: a timer fires at the configured tick rate; a surface is only
//! redrawn after the compositor has delivered the frame callback for its
//! previous commit. Hidden or powered-off outputs therefore stop receiving
//! callbacks and cost nothing. A tick that changes no cell commits nothing.

mod color;

use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use sctk::compositor::{CompositorHandler, CompositorState, Region};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use sctk::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use sctk::shell::xdg::XdgShell;
use sctk::shell::WaylandSurface;
use sctk::shm::raw::RawPool;
use sctk::shm::{Shm, ShmHandler};
use sctk::{
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm, delegate_xdg_shell,
    delegate_xdg_window, registry_handlers,
};
use smithay_client_toolkit as sctk;
use wayland_client::globals::{registry_queue_init, GlobalList};
use wayland_client::protocol::{wl_buffer, wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};

use crate::config::{Config, HdrMode};
use crate::font::Atlas;
use crate::grid::Grid;
use crate::raster::{self, Canvas, IRect};
use crate::scene::layout::{font_px_for, Layout};
use crate::scene::{Scene, Scratch};

pub use color::ColorState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleKind {
    Layer,
    Window,
    /// Full-screen overlay that exits on input (screensaver).
    Overlay,
    /// No surfaces: publish character grids for the Plasma wallpaper plugin.
    Export,
    /// No surfaces: periodically set a rendered PNG as the desktop wallpaper.
    Static(crate::session::LegacyDesktop),
}

/// Largest buffer side we allocate (16K is 15360; 16384 leaves headroom).
/// 16384 * 16384 * 4 bytes fits comfortably in i32 stride / usize math.
const MAX_SIDE: u32 = 16384;

/// Window-title prefix the GNOME extension uses to find renderer windows.
pub const WINDOW_TITLE_PREFIX: &str = "@io.github.battlestarsc.AnimatedSpaceBackground!";

enum Role {
    Layer(LayerSurface),
    Window(Window),
}

impl Role {
    fn wl_surface(&self) -> &wl_surface::WlSurface {
        match self {
            Role::Layer(l) => l.wl_surface(),
            Role::Window(w) => w.wl_surface(),
        }
    }
}

struct Buf {
    id: u64,
    _pool: RawPool,
    buffer: wl_buffer::WlBuffer,
    width: u32,
    height: u32,
    busy: bool,
    /// Grid whose pixels this buffer currently holds.
    content: Option<Rc<Grid>>,
    /// HDR buffers: 2101010 PQ; the 8-bit shadow holds the exact SDR image.
    hdr: bool,
}

impl Drop for Buf {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

struct Target {
    pw: u32,
    ph: u32,
    layout: Layout,
    atlas: Rc<Atlas>,
}

struct Out {
    output: wl_output::WlOutput,
    name: String,
    role: Role,
    viewport: Option<WpViewport>,
    frac: Option<WpFractionalScaleV1>,
    logical: Option<(u32, u32)>,
    scale120: u32,
    int_scale: i32,
    target: Option<Target>,
    buffers: Vec<Buf>,
    frame_pending: bool,
    created: Instant,
    last_commit: Option<Instant>,
    shown: Option<Rc<Grid>>,
    reserve: bool,
    font_scale: f64,
    configured: bool,
    /// Shadow canvas for HDR surfaces (exact 8-bit SDR image + boost byte).
    shadow: Vec<u32>,
    hdr: Option<color::SurfaceColor>,
}

/// (width, height, cell width, cell height, reserve-controls)
type GridKey = (u32, u32, u32, u32, bool);

pub struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    compositor: CompositorState,
    shm: Shm,
    layer_shell: Option<LayerShell>,
    xdg_shell: Option<XdgShell>,
    viewporter: Option<WpViewporter>,
    fractional: Option<WpFractionalScaleManagerV1>,
    color: ColorState,
    role: RoleKind,
    cfg: Config,
    config_path: Option<PathBuf>,
    font_path: PathBuf,
    scene: Scene,
    scene_free: Option<Scene>,
    outs: Vec<Out>,
    atlases: HashMap<u32, Rc<Atlas>>,
    grids: HashMap<GridKey, (f64, Rc<Grid>)>,
    scratch: Scratch,
    next_buf_id: u64,
    on_battery: bool,
    power_checked: Option<Instant>,
    pub exit: bool,
    reload: bool,
    /// Only used by the overlay role.
    pub input_seen: bool,
    input: InputState,
    stats: Stats,
    exports: Vec<(wl_output::WlOutput, String)>,
    publisher: crate::gridexport::Publisher,
    export_layouts: HashMap<(u32, u32, u64), (Rc<Atlas>, Layout)>,
    /// Outputs whose overrides were reported as not applying (once each).
    override_noted: Vec<String>,
    plugin_selected: bool,
    plugin_checked: Option<Instant>,
    static_done: Option<Instant>,
    static_slot: bool,
    mode_override: Option<crate::scene::Mode>,
    cloud_status: String,
}

#[derive(Default, Debug)]
struct Stats {
    frames: u64,
    cells: u64,
    pixels: u64,
}

impl App {
    fn fps(&self) -> f64 {
        if self.on_battery {
            self.cfg.battery_fps
        } else {
            self.cfg.fps
        }
    }

    fn scene_for(&mut self, reserve: bool) -> &Scene {
        if reserve == self.scene.params.reserve_controls {
            return &self.scene;
        }
        if self.scene_free.is_none() {
            let mut p = self.scene.params.clone();
            p.reserve_controls = reserve;
            self.scene_free = Some(Scene::new(p));
        }
        self.scene_free.as_ref().unwrap()
    }

    fn atlas(&mut self, px: u32) -> Result<Rc<Atlas>, String> {
        if let Some(a) = self.atlases.get(&px) {
            return Ok(a.clone());
        }
        let a = Rc::new(Atlas::new(&self.font_path, px)?);
        self.atlases.insert(px, a.clone());
        Ok(a)
    }

    fn create_out(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let info = self.output_state.info(&output);
        let name = info
            .as_ref()
            .and_then(|i| i.name.clone())
            .unwrap_or_else(|| format!("output-{}", output.id().protocol_id()));
        let ov = self.cfg.output(&name);
        if ov.enabled == Some(false) {
            log(&format!("{name}: disabled in config"));
            return;
        }
        let surface = self.compositor.create_surface(qh);
        // Never take input: clicks go to whatever is below / the desktop.
        if self.role != RoleKind::Overlay {
            if let Ok(region) = Region::new(&self.compositor) {
                surface.set_input_region(Some(region.wl_region()));
            }
        }
        let role = match self.role {
            RoleKind::Export | RoleKind::Static(_) => return,
            RoleKind::Layer | RoleKind::Overlay => {
                let ls = self.layer_shell.as_ref().expect("layer shell checked at startup");
                let (layer, ns) = if self.role == RoleKind::Overlay {
                    (Layer::Overlay, "animated-space-background-screensaver")
                } else {
                    (Layer::Background, "animated-space-background")
                };
                let l = ls.create_layer_surface(qh, surface.clone(), layer, Some(ns), Some(&output));
                l.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
                l.set_exclusive_zone(-1);
                l.set_size(0, 0);
                l.set_keyboard_interactivity(if self.role == RoleKind::Overlay {
                    KeyboardInteractivity::Exclusive
                } else {
                    KeyboardInteractivity::None
                });
                l.commit();
                Role::Layer(l)
            }
            RoleKind::Window => {
                let xdg = self.xdg_shell.as_ref().expect("xdg shell checked at startup");
                let w = xdg.create_window(surface.clone(), WindowDecorations::None, qh);
                // The GNOME extension matches windows by this title.
                w.set_title(format!("{WINDOW_TITLE_PREFIX}{name}"));
                w.set_app_id("io.github.battlestarsc.AnimatedSpaceBackground.Desktop");
                if let Some((lw, lh)) = info.as_ref().and_then(|i| i.logical_size) {
                    w.set_min_size(Some((lw as u32, lh as u32)));
                }
                w.commit();
                Role::Window(w)
            }
        };
        let viewport = self.viewporter.as_ref().map(|v| v.get_viewport(&surface, qh, ()));
        let frac = self.fractional.as_ref().map(|f| f.get_fractional_scale(&surface, qh, surface.clone()));
        let hdr = self.color.surface(&surface, qh);
        let reserve = ov.reserve_controls.unwrap_or(self.scene.params.reserve_controls);
        log(&format!("{name}: surface created"));
        self.outs.push(Out {
            output,
            name,
            role,
            viewport,
            frac,
            logical: None,
            scale120: 0,
            int_scale: info.map(|i| i.scale_factor).unwrap_or(1).max(1),
            target: None,
            buffers: Vec::new(),
            frame_pending: false,
            created: Instant::now(),
            last_commit: None,
            shown: None,
            reserve,
            font_scale: ov.font_scale.unwrap_or(self.cfg.font_scale),
            configured: false,
            shadow: Vec::new(),
            hdr,
        });
    }

    fn find_surface(&self, s: &wl_surface::WlSurface) -> Option<usize> {
        self.outs.iter().position(|o| o.role.wl_surface() == s)
    }

    /// Recompute pixel size / layout after a configure or scale change.
    fn update_target(&mut self, i: usize) {
        let Some((lw, lh)) = self.outs[i].logical else { return };
        let o = &self.outs[i];
        let use_frac = o.scale120 > 0 && o.viewport.is_some();
        // u64 throughout: sizes come from the compositor and are validated
        // before any buffer arithmetic in u32/i32.
        let (pw64, ph64) = if use_frac {
            ((lw as u64 * o.scale120 as u64 + 60) / 120, (lh as u64 * o.scale120 as u64 + 60) / 120)
        } else {
            let s = o.int_scale.max(1) as u64;
            (lw as u64 * s, lh as u64 * s)
        };
        if pw64 == 0 || ph64 == 0 || pw64 > MAX_SIDE as u64 * 8 || ph64 > MAX_SIDE as u64 * 8 {
            log(&format!("{}: ignoring implausible output size {pw64}x{ph64}", o.name));
            return;
        }
        let (mut pw, mut ph) = (pw64 as u32, ph64 as u32);
        let mut use_vp = use_frac;
        let max = self.cfg.max_buffer_pixels.max(320 * 200);
        if (pw as u64) * (ph as u64) > max && o.viewport.is_some() {
            let f = (max as f64 / (pw as f64 * ph as f64)).sqrt();
            pw = ((pw as f64 * f).floor() as u32).max(1);
            ph = ((ph as f64 * f).floor() as u32).max(1);
            use_vp = true;
        }
        if pw > MAX_SIDE || ph > MAX_SIDE {
            log(&format!(
                "{}: {pw}x{ph} exceeds the {MAX_SIDE}x{MAX_SIDE} buffer limit (no wp_viewporter to scale); skipping",
                o.name
            ));
            return;
        }
        if o.target.as_ref().is_some_and(|t| t.pw == pw && t.ph == ph) {
            return;
        }
        let font_scale = o.font_scale;
        let name = o.name.clone();
        let px = font_px_for(pw, ph, font_scale);
        let atlas = match self.atlas(px) {
            Ok(a) => a,
            Err(e) => {
                log(&format!("{name}: {e}"));
                return;
            }
        };
        let layout = match Layout::new(pw, ph, &atlas) {
            Ok(l) => l,
            Err(e) => {
                log(&format!("{name}: {e}"));
                return;
            }
        };
        let o = &mut self.outs[i];
        let surf = o.role.wl_surface().clone();
        if use_vp {
            surf.set_buffer_scale(1);
            if let Some(vp) = &o.viewport {
                vp.set_destination(lw as i32, lh as i32);
            }
        } else {
            if let Some(vp) = &o.viewport {
                vp.set_destination(-1, -1);
            }
            surf.set_buffer_scale(o.int_scale);
        }
        log(&format!(
            "{name}: logical {lw}x{lh}, buffer {pw}x{ph}{}, font {px}px, grid {}x{}",
            if use_vp { " (viewport)" } else { "" },
            layout.cols,
            layout.rows
        ));
        o.buffers.clear();
        o.shadow.clear();
        o.shown = None;
        o.target = Some(Target { pw, ph, layout, atlas });
    }

    fn grid_for(&mut self, i: usize, t: f64) -> Rc<Grid> {
        let reserve = self.outs[i].reserve;
        let key = {
            let l = &self.outs[i].target.as_ref().unwrap().layout;
            let k = l.key();
            (k.0, k.1, k.2, k.3, reserve)
        };
        if let Some((tt, g)) = self.grids.get(&key) {
            if *tt == t {
                return g.clone();
            }
        }
        let layout = self.outs[i].target.as_ref().unwrap().layout.clone();
        let mut scratch = std::mem::take(&mut self.scratch);
        let g = Rc::new(self.scene_for(reserve).grid(&layout, t, &mut scratch).0);
        self.scratch = scratch;
        self.grids.insert(key, (t, g.clone()));
        g
    }

    fn draw(&mut self, qh: &QueueHandle<Self>, i: usize, t: f64, force: bool) {
        if self.outs[i].target.is_none() || !self.outs[i].configured {
            return;
        }
        let grid = self.grid_for(i, t);
        let shm_fmt_hdr = self.outs[i].hdr.as_ref().filter(|h| h.active).map(|h| h.format);
        let hdr_on = shm_fmt_hdr.is_some();
        let o = &mut self.outs[i];
        if !force && o.shown.as_ref().is_some_and(|s| Rc::ptr_eq(s, &grid) || **s == *grid) {
            return;
        }
        let (pw, ph) = {
            let t = o.target.as_ref().unwrap();
            (t.pw, t.ph)
        };
        let hdr = shm_fmt_hdr.is_some();
        // Pick an idle buffer of the right size, or allocate (at most 2).
        o.buffers.retain(|b| b.width == pw && b.height == ph && b.hdr == hdr);
        let bi = match o.buffers.iter().position(|b| !b.busy) {
            Some(b) => b,
            None if o.buffers.len() < 2 => {
                let fmt = shm_fmt_hdr.unwrap_or(wl_shm::Format::Xrgb8888);
                let size = pw as usize * ph as usize * 4;
                let mut pool = match RawPool::new(size, &self.shm) {
                    Ok(p) => p,
                    Err(e) => {
                        log(&format!("{}: cannot allocate {size} byte buffer: {e}", o.name));
                        return;
                    }
                };
                let id = self.next_buf_id;
                self.next_buf_id += 1;
                // pw, ph <= MAX_SIDE (checked in update_target), so these fit.
                let buffer = pool.create_buffer(0, pw as i32, ph as i32, pw as i32 * 4, fmt, BufTag(id), qh);
                o.buffers.push(Buf { id, _pool: pool, buffer, width: pw, height: ph, busy: false, content: None, hdr });
                o.buffers.len() - 1
            }
            None => return, // both buffers still held by the compositor
        };
        let target = o.target.as_ref().unwrap();
        let (layout, atlas) = (&target.layout, &target.atlas);
        let buf = &mut o.buffers[bi];
        let full = buf.content.is_none();
        let rects: Vec<IRect> = if full {
            vec![IRect { x: 0, y: 0, w: pw as i32, h: ph as i32 }]
        } else {
            let dirty = grid.diff(buf.content.as_ref().unwrap(), !hdr);
            raster::dirty_rects(layout, atlas, &dirty)
        };
        let mmap = buf._pool.mmap();
        // SAFETY: the mapping is page aligned and sized pw*ph*4 bytes.
        let bytes = pw as usize * ph as usize * 4;
        let (pre, px, _) = unsafe { mmap[..bytes].align_to_mut::<u32>() };
        debug_assert!(pre.is_empty());
        if let (true, Some(sc)) = (hdr_on, o.hdr.as_mut()) {
            if o.shadow.len() != pw as usize * ph as usize {
                o.shadow = vec![0u32; pw as usize * ph as usize];
                // The shadow must hold the previous content for partial redraws.
                if let Some(c) = &buf.content {
                    let mut cv = Canvas { width: pw, height: ph, stride: pw, px: &mut o.shadow };
                    raster::render_full(c, layout, atlas, &mut cv);
                }
            }
            let mut cv = Canvas { width: pw, height: ph, stride: pw, px: &mut o.shadow };
            if full {
                raster::render_full(&grid, layout, atlas, &mut cv);
            } else {
                raster::render_rects(&grid, layout, atlas, &mut cv, &rects);
            }
            sc.convert(&o.shadow, px, pw, &rects);
        } else {
            let mut cv = Canvas { width: pw, height: ph, stride: pw, px };
            if full {
                raster::render_full(&grid, layout, atlas, &mut cv);
            } else {
                raster::render_rects(&grid, layout, atlas, &mut cv, &rects);
            }
        }
        self.stats.frames += 1;
        self.stats.pixels += rects.iter().map(|r| r.area() as u64).sum::<u64>();
        if !full {
            self.stats.cells += rects.len() as u64;
        }
        let surf = o.role.wl_surface().clone();
        surf.attach(Some(&buf.buffer), 0, 0);
        for r in raster::coalesce(rects, 48) {
            surf.damage_buffer(r.x, r.y, r.w, r.h);
        }
        surf.frame(qh, surf.clone());
        surf.commit();
        buf.busy = true;
        buf.content = Some(grid.clone());
        o.shown = Some(grid);
        o.frame_pending = true;
        o.last_commit = Some(Instant::now());
    }

    fn tick(&mut self, qh: &QueueHandle<Self>) {
        let status = self.scene.cloud_status();
        if status != self.cloud_status {
            if !status.is_empty() {
                log(&status);
            }
            self.cloud_status = status;
        }
        if self.power_checked.map_or(true, |p| p.elapsed() > Duration::from_secs(30)) {
            let b = crate::power::on_battery();
            if b != self.on_battery {
                log(if b { "on battery: lowering tick rate" } else { "on mains power" });
            }
            self.on_battery = b;
            self.power_checked = Some(Instant::now());
        }
        let t = crate::config::tick_time(crate::now(), self.fps());
        match self.role {
            RoleKind::Export => {
                if self.plugin_checked.map_or(true, |p| p.elapsed() > Duration::from_secs(30)) {
                    let sel = crate::session::plasma_plugin_selected();
                    if sel != self.plugin_selected || self.plugin_checked.is_none() {
                        log(if sel {
                            "Plasma wallpaper plugin selected: publishing grids"
                        } else {
                            "Plasma wallpaper plugin not selected: idle (checking every 30 s)"
                        });
                    }
                    self.plugin_selected = sel;
                    self.plugin_checked = Some(Instant::now());
                }
                if self.plugin_selected {
                    self.export_tick(t);
                }
                return;
            }
            RoleKind::Static(desk) => {
                self.static_tick(desk);
                return;
            }
            _ => {}
        }
        for i in 0..self.outs.len() {
            // Watchdog: a compositor may stop sending frame callbacks to a
            // window that is only shown through clones; never stall for good.
            if self.role == RoleKind::Window
                && self.outs[i].frame_pending
                && self.outs[i].last_commit.is_some_and(|c| c.elapsed() > Duration::from_secs(10))
            {
                self.outs[i].frame_pending = false;
            }
            let o = &self.outs[i];
            let awaiting_scale = o.frac.is_some() && o.scale120 == 0 && o.created.elapsed() < Duration::from_secs(1);
            if o.configured && o.target.is_none() && !awaiting_scale {
                self.update_target(i);
            }
            if !self.outs[i].frame_pending {
                self.draw(qh, i, t, false);
            }
        }
        // Drop cached grids of layouts no output uses any more.
        let live: Vec<_> = self
            .outs
            .iter()
            .filter_map(|o| o.target.as_ref().map(|t| (t.layout.key(), o.reserve)))
            .map(|(k, r)| (k.0, k.1, k.2, k.3, r))
            .collect();
        self.grids.retain(|k, _| live.contains(k));
    }

    /// Export role: publish one grid per distinct output pixel size. The
    /// plugin finds grids by size only, so outputs of the same size share
    /// one grid: the first by connector name decides its per-output
    /// overrides (`[outputs."NAME"]` font_scale / reserve_controls).
    fn export_tick(&mut self, t: f64) {
        let mut done: Vec<(u32, u32, String)> = Vec::new();
        let mut order: Vec<usize> = (0..self.exports.len()).collect();
        order.sort_by(|&a, &b| self.exports[a].1.cmp(&self.exports[b].1));
        for k in order {
            let (output, name) = self.exports[k].clone();
            let Some(info) = self.output_state.info(&output) else { continue };
            let Some(mode) = info.modes.iter().find(|m| m.current).or(info.modes.first()) else { continue };
            let (mut w, mut h) = (mode.dimensions.0.max(1) as u32, mode.dimensions.1.max(1) as u32);
            use wl_output::Transform as T;
            if matches!(info.transform, T::_90 | T::_270 | T::Flipped90 | T::Flipped270) {
                std::mem::swap(&mut w, &mut h);
            }
            if w > MAX_SIDE || h > MAX_SIDE {
                continue; // implausible mode reported by the compositor
            }
            let ov = self.cfg.output(&name);
            if ov.enabled == Some(false) {
                continue;
            }
            if let Some((_, _, first)) = done.iter().find(|d| d.0 == w && d.1 == h) {
                if (ov.font_scale.is_some() || ov.reserve_controls.is_some()) && !self.override_noted.contains(&name) {
                    log(&format!(
                        "{name}: same size as {first}, so it shows the same grid; its [outputs.\"{name}\"] \
                         overrides do not apply on Plasma"
                    ));
                    self.override_noted.push(name.clone());
                }
                continue;
            }
            done.push((w, h, name.clone()));
            let reserve = ov.reserve_controls.unwrap_or(self.scene.params.reserve_controls);
            let fs = ov.font_scale.unwrap_or(self.cfg.font_scale);
            let key = (w, h, fs.to_bits());
            if !self.export_layouts.contains_key(&key) {
                let px = font_px_for(w, h, fs);
                let built = self.atlas(px).and_then(|a| Layout::new(w, h, &a).map(|l| (a, l)));
                match built {
                    Ok(v) => {
                        log(&format!("{name}: publishing {w}x{h} grid ({}x{} cells)", v.1.cols, v.1.rows));
                        self.export_layouts.insert(key, v);
                    }
                    Err(e) => {
                        log(&format!("{name}: {e}"));
                        continue;
                    }
                }
            }
            let (atlas, layout) = self.export_layouts.get(&key).cloned().unwrap();
            let mut scratch = std::mem::take(&mut self.scratch);
            let grid = self.scene_for(reserve).grid(&layout, t, &mut scratch).0;
            self.scratch = scratch;
            match self.publisher.publish(&layout, &atlas, &grid) {
                Ok(true) => self.stats.frames += 1,
                Ok(false) => {}
                Err(e) => log(&format!("grid export: {e}")),
            }
        }
    }

    /// Legacy desktops: render the largest output's size and hand the image
    /// to the desktop every `static_refresh` seconds.
    fn static_tick(&mut self, desk: crate::session::LegacyDesktop) {
        let every = Duration::from_secs_f64(self.cfg.static_refresh.max(30.0));
        if self.static_done.is_some_and(|d| d.elapsed() < every) {
            return;
        }
        let mut best = (0u32, 0u32);
        for (output, _) in &self.exports {
            if let Some(info) = self.output_state.info(output) {
                if let Some(m) = info.modes.iter().find(|m| m.current).or(info.modes.first()) {
                    let (w, h) = (m.dimensions.0.max(0) as u32, m.dimensions.1.max(0) as u32);
                    if w as u64 * h as u64 > best.0 as u64 * best.1 as u64 {
                        best = (w, h);
                    }
                }
            }
        }
        if best.0 == 0 {
            return;
        }
        // Keep the wallpaper itself modest: GNOME/Plasma scale it anyway.
        let (mut w, mut h) = best;
        while w as u64 * h as u64 > 7680 * 4320 {
            w /= 2;
            h /= 2;
        }
        self.static_done = Some(Instant::now());
        let dir = match crate::config::data_dir() {
            Ok(d) => d,
            Err(e) => return log(&format!("static wallpaper: {e}")),
        };
        let t = crate::now();
        let slot = if self.static_slot { 'b' } else { 'a' };
        self.static_slot = !self.static_slot;
        let path = dir.join(format!("wallpaper-{slot}.png"));
        match crate::frame::write_frame_png(&self.cfg, &self.scene, w, h, t, Some(path.clone()))
            .and_then(|p| crate::session::apply_static_wallpaper(desk, &p))
        {
            Ok(()) => self.stats.frames += 1,
            Err(e) => log(&format!("static wallpaper: {e}")),
        }
    }

    fn reload_config(&mut self, qh: &QueueHandle<Self>) {
        match Config::load(self.config_path.as_deref()) {
            Ok(mut c) => {
                if let Some(m) = self.mode_override {
                    c.mode = m;
                }
                log("configuration reloaded");
                self.scene = Scene::new(c.scene_params());
                self.scene_free = None;
                self.cfg = c;
                self.grids.clear();
                self.export_layouts.clear();
                self.override_noted.clear();
                for i in 0..self.outs.len() {
                    let ov = self.cfg.output(&self.outs[i].name);
                    self.outs[i].reserve = ov.reserve_controls.unwrap_or(self.scene.params.reserve_controls);
                    self.outs[i].font_scale = ov.font_scale.unwrap_or(self.cfg.font_scale);
                    self.outs[i].target = None;
                    self.update_target(i);
                    self.draw(qh, i, crate::config::tick_time(crate::now(), self.fps()), true);
                }
            }
            Err(e) => log(&format!("config reload failed, keeping previous settings: {e}")),
        }
    }
}

pub fn log(msg: &str) {
    eprintln!("animated-space-background: {msg}");
}

/// Screensaver input: any key, button or scroll, or pointer travel beyond a
/// small threshold after a grace period, ends the screensaver.
#[derive(Default)]
struct InputState {
    seats: Vec<wl_seat::WlSeat>,
    pointers: Vec<wl_pointer::WlPointer>,
    keyboards: Vec<wl_keyboard::WlKeyboard>,
    started: Option<Instant>,
    origin: Option<(f64, f64)>,
}

impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: wayland_client::WEnum::Value(caps) } = event {
            if caps.contains(wl_seat::Capability::Pointer) && app.input.pointers.is_empty() {
                app.input.pointers.push(seat.get_pointer(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && app.input.keyboards.is_empty() {
                app.input.keyboards.push(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        ptr: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let grace = app.input.started.map_or(true, |s| s.elapsed() < Duration::from_millis(1500));
        match event {
            wl_pointer::Event::Enter { serial, surface_x, surface_y, .. } => {
                ptr.set_cursor(serial, None, 0, 0); // hide the cursor
                app.input.origin = Some((surface_x, surface_y));
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                let o = *app.input.origin.get_or_insert((surface_x, surface_y));
                if grace {
                    app.input.origin = Some((surface_x, surface_y));
                } else if (surface_x - o.0).hypot(surface_y - o.1) > 24.0 {
                    app.input_seen = true;
                }
            }
            wl_pointer::Event::Button { .. } | wl_pointer::Event::Axis { .. } if !grace => app.input_seen = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let grace = app.input.started.map_or(true, |s| s.elapsed() < Duration::from_millis(500));
        if let wl_keyboard::Event::Key { state: wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed), .. } =
            event
        {
            if !grace {
                app.input_seen = true;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BufTag(u64);

impl Dispatch<wl_buffer::WlBuffer, BufTag> for App {
    fn event(
        app: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        tag: &BufTag,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for o in &mut app.outs {
                for b in &mut o.buffers {
                    if b.id == tag.0 {
                        b.busy = false;
                    }
                }
            }
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, f: i32) {
        if let Some(i) = self.find_surface(surface) {
            if self.outs[i].int_scale != f {
                self.outs[i].int_scale = f.max(1);
                self.update_target(i);
            }
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        if let Some(i) = self.find_surface(surface) {
            self.outs[i].frame_pending = false;
            // Catch up immediately if the tick already moved on while we waited.
            let t = crate::config::tick_time(crate::now(), self.fps());
            if self.grids.values().any(|(tt, _)| *tt != t) || self.outs[i].shown.is_none() {
                self.draw(qh, i, t, false);
            }
        }
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.outs.len() + self.exports.len() >= 16 {
            log("more than 16 outputs; ignoring the rest");
            return;
        }
        if matches!(self.role, RoleKind::Export | RoleKind::Static(_)) {
            let name = self
                .output_state
                .info(&output)
                .and_then(|i| i.name)
                .unwrap_or_else(|| format!("output-{}", output.id().protocol_id()));
            self.exports.push((output, name));
            return;
        }
        self.create_out(qh, output);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if let Some(e) = self.exports.iter_mut().find(|(o, _)| *o == output) {
            if let Some(n) = self.output_state.info(&output).and_then(|i| i.name) {
                e.1 = n;
            }
        }
        if let Some(i) = self.outs.iter().position(|o| o.output == output) {
            if let Some(info) = self.output_state.info(&output) {
                if let Some(n) = info.name {
                    self.outs[i].name = n;
                }
                if self.fractional.is_none() && info.scale_factor != self.outs[i].int_scale {
                    self.outs[i].int_scale = info.scale_factor.max(1);
                    self.update_target(i);
                }
            }
        }
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.exports.retain(|(o, _)| *o != output);
        if let Some(i) = self.outs.iter().position(|o| o.output == output) {
            let o = self.outs.remove(i);
            log(&format!("{}: output removed", o.name));
            if let Some(f) = &o.frac {
                f.destroy();
            }
            if let Some(v) = &o.viewport {
                v.destroy();
            }
        }
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        for o in self.outs.iter().filter(|o| matches!(&o.role, Role::Layer(l) if l == layer)) {
            log(&format!("{}: surface closed by compositor", o.name));
        }
        self.outs.retain(|o| !matches!(&o.role, Role::Layer(l) if l == layer));
    }
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(i) = self.outs.iter().position(|o| matches!(&o.role, Role::Layer(l) if l == layer)) else { return };
        let (mut w, mut h) = cfg.new_size;
        if w == 0 || h == 0 {
            if let Some((lw, lh)) = self.output_state.info(&self.outs[i].output).and_then(|i| i.logical_size) {
                w = lw as u32;
                h = lh as u32;
            }
        }
        if w == 0 || h == 0 {
            return;
        }
        self.outs[i].logical = Some((w, h));
        self.configured(qh, i);
    }
}

impl App {
    /// After a configure: size the buffers and draw, unless a fractional
    /// scale is still expected (then the scale event or the next tick draws,
    /// avoiding a throw-away buffer at the wrong size).
    fn configured(&mut self, qh: &QueueHandle<Self>, i: usize) {
        self.outs[i].configured = true;
        if self.outs[i].frac.is_some() && self.outs[i].scale120 == 0 && self.outs[i].shown.is_none() {
            return;
        }
        self.update_target(i);
        let t = crate::config::tick_time(crate::now(), self.fps());
        self.draw(qh, i, t, true);
    }
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, window: &Window) {
        self.outs.retain(|o| !matches!(&o.role, Role::Window(w) if w == window));
        if self.outs.is_empty() {
            self.exit = true;
        }
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, window: &Window, cfg: WindowConfigure, _: u32) {
        let Some(i) = self.outs.iter().position(|o| matches!(&o.role, Role::Window(w) if w == window)) else { return };
        let (w, h) = match cfg.new_size {
            (Some(w), Some(h)) => (w.get(), h.get()),
            _ => match self.output_state.info(&self.outs[i].output).and_then(|i| i.logical_size) {
                Some((w, h)) => (w as u32, h as u32),
                None => (1920, 1080),
            },
        };
        self.outs[i].logical = Some((w, h));
        self.configured(qh, i);
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

impl Dispatch<WpViewporter, ()> for App {
    fn event(
        _: &mut Self,
        _: &WpViewporter,
        _: <WpViewporter as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<WpViewport, ()> for App {
    fn event(
        _: &mut Self,
        _: &WpViewport,
        _: <WpViewport as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<WpFractionalScaleManagerV1, ()> for App {
    fn event(
        _: &mut Self,
        _: &WpFractionalScaleManagerV1,
        _: <WpFractionalScaleManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<WpFractionalScaleV1, wl_surface::WlSurface> for App {
    fn event(
        app: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        surface: &wl_surface::WlSurface,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            if let Some(i) = app.find_surface(surface) {
                if app.outs[i].scale120 != scale {
                    app.outs[i].scale120 = scale;
                    app.update_target(i);
                    if app.outs[i].configured {
                        let t = crate::config::tick_time(crate::now(), app.fps());
                        app.draw(qh, i, t, true);
                    }
                }
            }
        }
    }
}

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_layer!(App);
delegate_xdg_shell!(App);
delegate_xdg_window!(App);
delegate_registry!(App);

/// Hold an exclusive lock so only one daemon runs per Wayland display.
fn single_instance(tag: &str) -> Result<Option<std::fs::File>, String> {
    let dir = crate::config::runtime_dir()?;
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let safe: String = display.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let path = dir.join(format!("{tag}-{safe}.lock"));
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    match rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(f)),
        Err(_) => Ok(None),
    }
}

fn bind_optional<I, U>(globals: &GlobalList, qh: &QueueHandle<App>, version: u32, data: U) -> Option<I>
where
    I: Proxy + 'static,
    U: Send + Sync + 'static,
    App: Dispatch<I, U>,
{
    globals.bind::<I, App, U>(qh, 1..=version, data).ok()
}

pub struct RunOptions {
    pub role: RoleKind,
    pub config_path: Option<PathBuf>,
    /// `--mode` given on the command line: kept across config reloads.
    pub mode: Option<crate::scene::Mode>,
}

/// Run the presenter until SIGTERM/SIGINT (or, for the overlay, input).
pub fn run(cfg: Config, opts: RunOptions) -> Result<(), String> {
    let lock_tag = match opts.role {
        RoleKind::Overlay => "screensaver",
        RoleKind::Export => "export",
        RoleKind::Static(_) => "static",
        _ => "daemon",
    };
    let _lock = match single_instance(lock_tag)? {
        Some(l) => l,
        None => {
            log("already running for this Wayland display; exiting");
            return Ok(());
        }
    };
    let font_path = crate::font::resolve_font(cfg.font.as_deref())?;
    let conn = Connection::connect_to_env().map_err(|e| format!("cannot connect to the Wayland display: {e}"))?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn).map_err(|e| format!("Wayland registry: {e}"))?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| format!("wl_compositor: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh).ok();
    let xdg_shell = if opts.role == RoleKind::Window { XdgShell::bind(&globals, &qh).ok() } else { None };
    match opts.role {
        RoleKind::Layer | RoleKind::Overlay if layer_shell.is_none() => {
            return Err("this compositor does not support wlr-layer-shell. On GNOME the \
                        animated-space-background GNOME extension starts the wallpaper; on KDE Plasma select the \
                        \"Animated Space Background\" wallpaper plugin. See `animated-space-background enable`."
                .into())
        }
        RoleKind::Window if xdg_shell.is_none() => return Err("compositor lacks xdg_wm_base".into()),
        _ => {}
    }
    let viewporter = bind_optional::<WpViewporter, ()>(&globals, &qh, 1, ());
    let fractional = bind_optional::<WpFractionalScaleManagerV1, ()>(&globals, &qh, 1, ());
    let color = ColorState::bind(&globals, &qh, &cfg.hdr);
    if cfg.low_priority {
        let _ = rustix::process::setpriority_process(None, 10);
    }
    let scene = Scene::new(cfg.scene_params());
    if cfg.mode == crate::scene::Mode::Real {
        log("real mode: real sun, Moon phase, night lights and cloud cover");
    }
    let mut app = App {
        mode_override: opts.mode,
        cloud_status: String::new(),
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        shm,
        layer_shell,
        xdg_shell,
        viewporter,
        fractional,
        color,
        role: opts.role,
        cfg,
        config_path: opts.config_path,
        font_path,
        scene,
        scene_free: None,
        outs: Vec::new(),
        atlases: HashMap::new(),
        grids: HashMap::new(),
        scratch: Scratch::default(),
        next_buf_id: 1,
        on_battery: false,
        power_checked: None,
        exit: false,
        reload: false,
        input_seen: false,
        input: InputState::default(),
        stats: Stats::default(),
        exports: Vec::new(),
        publisher: Default::default(),
        export_layouts: HashMap::new(),
        override_noted: Vec::new(),
        plugin_selected: false,
        plugin_checked: None,
        static_done: None,
        static_slot: false,
    };
    if app.role == RoleKind::Overlay {
        app.input.started = Some(Instant::now());
        let seats: Vec<u32> =
            globals.contents().with_list(|l| l.iter().filter(|g| g.interface == "wl_seat").map(|g| g.name).collect());
        for name in seats {
            app.input.seats.push(globals.registry().bind::<wl_seat::WlSeat, _, App>(name, 1, &qh, ()));
        }
    }
    let pid_path = crate::config::runtime_dir().ok().map(|d| d.join(format!("{lock_tag}.pid")));
    if let Some(p) = &pid_path {
        let _ = std::fs::write(p, format!("{}\n", std::process::id()));
    }
    if app.cfg.hdr.mode == HdrMode::Off {
        log("HDR highlights disabled by config");
    }

    let mut event_loop: EventLoop<App> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let handle: LoopHandle<App> = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(handle.clone()).map_err(|e| format!("event loop: {e}"))?;

    // Signals arrive through a self-pipe so they wake the loop immediately.
    let (term_rd, term_wr) = UnixStream::pair().map_err(|e| e.to_string())?;
    let (hup_rd, hup_wr) = UnixStream::pair().map_err(|e| e.to_string())?;
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::low_level::pipe::register(sig, term_wr.try_clone().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    signal_hook::low_level::pipe::register(signal_hook::consts::SIGHUP, hup_wr).map_err(|e| e.to_string())?;
    term_rd.set_nonblocking(true).map_err(|e| e.to_string())?;
    hup_rd.set_nonblocking(true).map_err(|e| e.to_string())?;
    handle
        .insert_source(Generic::new(term_rd, Interest::READ, Mode::Level), |_, s, app| {
            let mut b = [0u8; 64];
            let _ = std::io::Read::read(unsafe { s.get_mut() }, &mut b);
            app.exit = true;
            Ok(PostAction::Continue)
        })
        .map_err(|e| e.to_string())?;
    handle
        .insert_source(Generic::new(hup_rd, Interest::READ, Mode::Level), |_, s, app| {
            let mut b = [0u8; 64];
            let _ = std::io::Read::read(unsafe { s.get_mut() }, &mut b);
            app.reload = true;
            Ok(PostAction::Continue)
        })
        .map_err(|e| e.to_string())?;

    let qh_t = qh.clone();
    handle
        .insert_source(Timer::immediate(), move |_, _, app| {
            app.tick(&qh_t);
            // Align the next tick to the wall-clock tick boundary.
            // Export role with the Plasma plugin not selected: just re-check rarely.
            if app.role == RoleKind::Export && !app.plugin_selected {
                return TimeoutAction::ToDuration(Duration::from_secs(30));
            }
            if let RoleKind::Static(_) = app.role {
                return TimeoutAction::ToDuration(Duration::from_secs(15));
            }
            let fps = app.fps();
            let now = crate::now();
            let next = crate::config::tick_time(now, fps) + 1.0 / fps;
            TimeoutAction::ToDuration(Duration::from_secs_f64((next - now).max(0.005)))
        })
        .map_err(|e| e.to_string())?;

    let started = Instant::now();
    while !app.exit {
        event_loop.dispatch(None, &mut app).map_err(|e| format!("event loop: {e}"))?;
        if app.reload {
            app.reload = false;
            app.reload_config(&qh);
        }
        if app.role == RoleKind::Overlay && app.input_seen {
            break;
        }
    }
    if let Some(p) = &pid_path {
        let _ = std::fs::remove_file(p);
    }
    log(&format!(
        "exiting after {:.0}s: {} commits, {} damage rects, {:.1} Mpx painted",
        started.elapsed().as_secs_f64(),
        app.stats.frames,
        app.stats.cells,
        app.stats.pixels as f64 / 1e6
    ));
    Ok(())
}

/// Connected outputs: (connector name, physical width, height, scale factor).
#[derive(Debug, Clone)]
pub struct OutputDesc {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub scale: i32,
    pub description: String,
}

struct Lister {
    registry_state: RegistryState,
    output_state: OutputState,
}

impl OutputHandler for Lister {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ProvidesRegistryState for Lister {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

delegate_output!(Lister);
delegate_registry!(Lister);

pub fn list_outputs() -> Result<Vec<OutputDesc>, String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("cannot connect to the Wayland display: {e}"))?;
    let (globals, mut queue) = registry_queue_init::<Lister>(&conn).map_err(|e| format!("Wayland registry: {e}"))?;
    let qh = queue.handle();
    let mut l = Lister { registry_state: RegistryState::new(&globals), output_state: OutputState::new(&globals, &qh) };
    for _ in 0..3 {
        queue.roundtrip(&mut l).map_err(|e| e.to_string())?;
    }
    let mut out = Vec::new();
    for o in l.output_state.outputs() {
        let Some(info) = l.output_state.info(&o) else { continue };
        let Some(m) = info.modes.iter().find(|m| m.current).or(info.modes.first()) else { continue };
        let (mut w, mut h) = (m.dimensions.0.max(0) as u32, m.dimensions.1.max(0) as u32);
        use wl_output::Transform as T;
        if matches!(info.transform, T::_90 | T::_270 | T::Flipped90 | T::Flipped270) {
            std::mem::swap(&mut w, &mut h);
        }
        out.push(OutputDesc {
            name: info.name.clone().unwrap_or_else(|| format!("output-{}", info.id)),
            width: w,
            height: h,
            scale: info.scale_factor,
            description: info.description.clone().unwrap_or_else(|| format!("{} {}", info.make, info.model)),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}
