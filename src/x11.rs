//! X11 presenter, for Cinnamon (Linux Mint) on its X11 session.
//!
//! One desktop-type window per monitor (`_NET_WM_WINDOW_TYPE_DESKTOP`,
//! sticky, below, no input), the same CPU renderer as the Wayland
//! presenter, and only the damaged rectangles sent with core-protocol
//! `PutImage`: no MIT-SHM, so no shared mapping and no new `unsafe`, and no
//! GPU context. A 4K tick typically sends well under 1 MB.
//!
//! Stacking: Muffin keeps desktop-type windows in its bottom layer, and our
//! window asks to go to the bottom of it, so `nemo-desktop`'s icon window
//! (also desktop type, transparent) stays above us. The input shape is
//! empty, so clicks reach whatever is below: nemo-desktop or the root.
//!
//! Visibility: X11 has no frame callbacks. Drawing pauses while DPMS has
//! the displays off; behind full-screen windows it continues (cheap: only
//! changed cells are sent). Not verified on a real Cinnamon session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::config::Config;
use crate::frame::Prepared;
use crate::grid::Grid;
use crate::raster::{self, Canvas, IRect};
use crate::scene::{Mode, Scene, Scratch};

fn log(msg: &str) {
    eprintln!("animated-space-background: {msg}");
}

fn xerr<E: std::fmt::Display>(e: E) -> String {
    format!("X11: {e}")
}

/// A monitor rectangle in root-window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
}

struct Out {
    mon: Monitor,
    win: xproto::Window,
    gc: xproto::Gcontext,
    prep: Prepared,
    px: Vec<u32>,
    prev: Option<Grid>,
    full: bool,
}

struct Atoms {
    wm_type: u32,
    wm_type_desktop: u32,
    wm_state: u32,
    states: [u32; 4],
    wm_desktop: u32,
    motif: u32,
    net_name: u32,
    utf8: u32,
}

fn atom(c: &RustConnection, name: &str) -> Result<u32, String> {
    Ok(c.intern_atom(false, name.as_bytes()).map_err(xerr)?.reply().map_err(xerr)?.atom)
}

impl Atoms {
    fn new(c: &RustConnection) -> Result<Atoms, String> {
        Ok(Atoms {
            wm_type: atom(c, "_NET_WM_WINDOW_TYPE")?,
            wm_type_desktop: atom(c, "_NET_WM_WINDOW_TYPE_DESKTOP")?,
            wm_state: atom(c, "_NET_WM_STATE")?,
            states: [
                atom(c, "_NET_WM_STATE_BELOW")?,
                atom(c, "_NET_WM_STATE_STICKY")?,
                atom(c, "_NET_WM_STATE_SKIP_TASKBAR")?,
                atom(c, "_NET_WM_STATE_SKIP_PAGER")?,
            ],
            wm_desktop: atom(c, "_NET_WM_DESKTOP")?,
            motif: atom(c, "_MOTIF_WM_HINTS")?,
            net_name: atom(c, "_NET_WM_NAME")?,
            utf8: atom(c, "UTF8_STRING")?,
        })
    }
}

/// How often the monitor list is re-read, besides the RandR events.
const MONITOR_CHECK_SECS: u64 = 5;

/// Monitors from RandR 1.5, or the whole screen if that is unavailable.
fn monitors(c: &RustConnection, root: xproto::Window, screen: &xproto::Screen) -> Vec<Monitor> {
    let whole = vec![Monitor { x: 0, y: 0, w: screen.width_in_pixels, h: screen.height_in_pixels }];
    let Ok(cookie) = c.randr_get_monitors(root, true) else { return whole };
    match cookie.reply() {
        Ok(r) if !r.monitors.is_empty() => {
            dedup_monitors(r.monitors.iter().map(|m| Monitor { x: m.x, y: m.y, w: m.width, h: m.height }).collect())
        }
        _ => whole,
    }
}

/// Drop zero-sized and duplicate (mirrored) monitors; keep at most 8.
pub fn dedup_monitors(v: Vec<Monitor>) -> Vec<Monitor> {
    let mut out: Vec<Monitor> = Vec::new();
    for m in v {
        if m.w >= 64 && m.h >= 64 && !out.contains(&m) {
            out.push(m);
        }
    }
    out.truncate(8);
    out
}

/// Rows per `PutImage` so a request stays below the server's limit.
pub fn rows_per_request(max_bytes: usize, width: u32) -> u32 {
    let row = width as usize * 4;
    (((max_bytes.saturating_sub(64)) / row.max(1)).max(1)).min(u32::MAX as usize) as u32
}

/// Merge runs that share a cell row (same y and height) into one span per
/// row: a big update (the foreground re-shades every `earth_step`) then
/// costs at most about one frame, without the overlap of band merging.
pub fn per_row(runs: Vec<IRect>) -> Vec<IRect> {
    let mut out: Vec<IRect> = Vec::new();
    for r in runs {
        match out.last_mut() {
            Some(last) if last.y == r.y && last.h == r.h => *last = last.union(r),
            _ => out.push(r),
        }
    }
    out
}

struct X {
    c: RustConnection,
    root: xproto::Window,
    depth: u8,
    visual: u32,
    atoms: Atoms,
    max_bytes: usize,
    xfixes: bool,
}

impl X {
    fn create(&self, mon: Monitor) -> Result<(xproto::Window, xproto::Gcontext), String> {
        let c = &self.c;
        let win = c.generate_id().map_err(xerr)?;
        let aux = xproto::CreateWindowAux::new()
            .background_pixel(0x000F_0E14)
            .event_mask(xproto::EventMask::EXPOSURE | xproto::EventMask::STRUCTURE_NOTIFY);
        c.create_window(
            self.depth,
            win,
            self.root,
            mon.x,
            mon.y,
            mon.w,
            mon.h,
            0,
            xproto::WindowClass::INPUT_OUTPUT,
            self.visual,
            &aux,
        )
        .map_err(xerr)?;
        let a = &self.atoms;
        let atom_t: u32 = xproto::AtomEnum::ATOM.into();
        let card_t: u32 = xproto::AtomEnum::CARDINAL.into();
        c.change_property32(xproto::PropMode::REPLACE, win, a.wm_type, atom_t, &[a.wm_type_desktop]).map_err(xerr)?;
        c.change_property32(xproto::PropMode::REPLACE, win, a.wm_state, atom_t, &a.states).map_err(xerr)?;
        c.change_property32(xproto::PropMode::REPLACE, win, a.wm_desktop, card_t, &[0xFFFF_FFFF]).map_err(xerr)?;
        // Motif hints: flags = decorations, decorations = none.
        c.change_property32(xproto::PropMode::REPLACE, win, a.motif, a.motif, &[2, 0, 0, 0, 0]).map_err(xerr)?;
        let name = b"animated-space-background";
        c.change_property8(xproto::PropMode::REPLACE, win, a.net_name, a.utf8, name).map_err(xerr)?;
        let str_t: u32 = xproto::AtomEnum::STRING.into();
        let wm_name: u32 = xproto::AtomEnum::WM_NAME.into();
        let wm_class: u32 = xproto::AtomEnum::WM_CLASS.into();
        c.change_property8(xproto::PropMode::REPLACE, win, wm_name, str_t, name).map_err(xerr)?;
        c.change_property8(
            xproto::PropMode::REPLACE,
            win,
            wm_class,
            str_t,
            b"animated-space-background\0Animated-space-background\0",
        )
        .map_err(xerr)?;
        if self.xfixes {
            // Empty input shape: clicks pass through to the icons or the root.
            let region = c.generate_id().map_err(xerr)?;
            c.xfixes_create_region(region, &[]).map_err(xerr)?;
            c.xfixes_set_window_shape_region(win, x11rb::protocol::shape::SK::INPUT, 0, 0, region).map_err(xerr)?;
            c.xfixes_destroy_region(region).map_err(xerr)?;
        }
        let gc = c.generate_id().map_err(xerr)?;
        c.create_gc(gc, win, &xproto::CreateGCAux::new().graphics_exposures(0)).map_err(xerr)?;
        c.map_window(win).map_err(xerr)?;
        c.configure_window(win, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::BELOW))
            .map_err(xerr)?;
        c.flush().map_err(xerr)?;
        Ok((win, gc))
    }

    /// Send a rectangle of the output's pixels.
    fn put(&self, o: &Out, r: IRect) -> Result<u64, String> {
        let Some(r) = r.clip(o.mon.w as i32, o.mon.h as i32) else { return Ok(0) };
        let w = o.mon.w as usize;
        let step = rows_per_request(self.max_bytes, r.w as u32) as i32;
        let mut sent = 0u64;
        let mut y = r.y;
        let mut buf: Vec<u8> = Vec::with_capacity((r.w as usize) * 4 * step.min(r.h) as usize);
        while y < r.y + r.h {
            let rows = step.min(r.y + r.h - y);
            buf.clear();
            for yy in y..y + rows {
                let start = yy as usize * w + r.x as usize;
                for p in &o.px[start..start + r.w as usize] {
                    buf.extend_from_slice(&p.to_le_bytes());
                }
            }
            self.c
                .put_image(
                    xproto::ImageFormat::Z_PIXMAP,
                    o.win,
                    o.gc,
                    r.w as u16,
                    rows as u16,
                    r.x as i16,
                    y as i16,
                    0,
                    self.depth,
                    &buf,
                )
                .map_err(xerr)?;
            sent += buf.len() as u64;
            y += rows;
        }
        Ok(sent)
    }
}

fn display_tag() -> String {
    let d = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
    d.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

fn single_instance() -> Result<Option<std::fs::File>, String> {
    let dir = crate::config::runtime_dir()?;
    let path = dir.join(format!("daemon-x11-{}.lock", display_tag()));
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

pub fn run(mut cfg: Config, config_path: Option<PathBuf>, mode: Option<Mode>) -> Result<(), String> {
    let Some(_lock) = single_instance()? else {
        log("already running for this X display; exiting");
        return Ok(());
    };
    if let Some(m) = mode {
        cfg.mode = m;
    }
    let font_path = crate::font::resolve_font(cfg.font.as_deref())?;
    let (c, screen_num) = x11rb::connect(None).map_err(|e| format!("cannot connect to the X display: {e}"))?;
    let setup = c.setup();
    let screen = setup.roots[screen_num].clone();
    if setup.image_byte_order != xproto::ImageOrder::LSB_FIRST {
        return Err("X11: only little-endian image byte order is supported".into());
    }
    let depth = screen.root_depth;
    let bpp32 = setup.pixmap_formats.iter().any(|f| f.depth == depth && f.bits_per_pixel == 32);
    if depth != 24 && depth != 32 || !bpp32 {
        return Err(format!("X11: unsupported root depth {depth} (need 24 or 32 bits in 32-bit pixels)"));
    }
    let xfixes = c.xfixes_query_version(5, 0).ok().and_then(|ck| ck.reply().ok()).is_some();
    if !xfixes {
        log("XFIXES missing: the wallpaper window will take clicks on the bare desktop");
    }
    let mask = randr::NotifyMask::SCREEN_CHANGE | randr::NotifyMask::CRTC_CHANGE | randr::NotifyMask::OUTPUT_CHANGE;
    if c.randr_select_input(screen.root, mask).is_err() {
        log("RandR missing: monitor changes need a restart");
    }
    let atoms = Atoms::new(&c)?;
    let max_bytes = c.maximum_request_bytes();
    let x = X { c, root: screen.root, depth, visual: screen.root_visual, atoms, max_bytes, xfixes };
    if cfg.low_priority {
        let _ = rustix::process::setpriority_process(None, 10);
    }
    let pid_path = crate::config::runtime_dir().ok().map(|d| d.join("daemon.pid"));
    if let Some(p) = &pid_path {
        let _ = std::fs::write(p, format!("{}\n", std::process::id()));
    }
    let exit = Arc::new(AtomicBool::new(false));
    let reload = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(sig, exit.clone()).map_err(|e| e.to_string())?;
    }
    signal_hook::flag::register(signal_hook::consts::SIGHUP, reload.clone()).map_err(|e| e.to_string())?;

    let mut scene = Scene::new(cfg.scene_params());
    let mut outs: Vec<Out> = Vec::new();
    let mut atlases: HashMap<(u32, u32), Prepared> = HashMap::new();
    let mut rebuild = true;
    let mut scratch = Scratch::default();
    let mut on_battery = crate::power::on_battery();
    let mut power_checked = Instant::now();
    let mut dpms_off = false;
    let mut dpms_checked: Option<Instant> = None;
    let mut monitors_checked = Instant::now();
    let mut last_t = f64::NAN;
    let mut flare_status = String::new();
    let (mut ticks, mut bytes) = (0u64, 0u64);
    let started = Instant::now();
    log(&format!(
        "X11 presenter on {} ({} scene)",
        std::env::var("DISPLAY").unwrap_or_default(),
        cfg.scene_params().kind.as_str()
    ));

    while !exit.load(Ordering::Relaxed) {
        if reload.swap(false, Ordering::Relaxed) {
            match Config::load(config_path.as_deref()) {
                Ok(mut c2) => {
                    if let Some(m) = mode {
                        c2.mode = m;
                    }
                    cfg = c2;
                    scene = Scene::new(cfg.scene_params());
                    atlases.clear();
                    rebuild = true;
                    log("configuration reloaded");
                }
                Err(e) => log(&format!("config reload failed, keeping previous settings: {e}")),
            }
        }
        if rebuild {
            rebuild = false;
            for o in outs.drain(..) {
                let _ = x.c.destroy_window(o.win);
                let _ = x.c.free_gc(o.gc);
            }
            for mon in monitors(&x.c, x.root, &screen) {
                let key = (mon.w as u32, mon.h as u32);
                let prep = match atlases.get(&key) {
                    Some(p) => Prepared { atlas: p.atlas.clone(), layout: p.layout.clone() },
                    None => {
                        let p = crate::frame::prepare(&font_path, key.0, key.1, cfg.font_scale, None)?;
                        atlases.insert(key, Prepared { atlas: p.atlas.clone(), layout: p.layout.clone() });
                        p
                    }
                };
                let (win, gc) = x.create(mon)?;
                let n = mon.w as usize * mon.h as usize;
                outs.push(Out { mon, win, gc, prep, px: vec![0; n], prev: None, full: true });
                log(&format!("monitor {}x{}+{}+{}", mon.w, mon.h, mon.x, mon.y));
            }
            last_t = f64::NAN;
        }
        // Events.
        loop {
            match x.c.poll_for_event() {
                Ok(Some(ev)) => match ev {
                    Event::Expose(e) => {
                        if let Some(o) = outs.iter_mut().find(|o| o.win == e.window) {
                            // Re-send the exposed area from our copy.
                            let r = IRect { x: e.x as i32, y: e.y as i32, w: e.width as i32, h: e.height as i32 };
                            if o.prev.is_some() {
                                bytes += x.put(o, r)?;
                            } else {
                                o.full = true;
                            }
                        }
                    }
                    Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => rebuild = true,
                    Event::Error(e) => log(&format!("X11 error: {e:?}")),
                    _ => {}
                },
                Ok(None) => break,
                Err(e) => return Err(format!("X11 connection lost: {e}")),
            }
        }
        // Not every layout change arrives as an event (a RandR 1.5 monitor
        // set with `xrandr --setmonitor` sends none, and the session may
        // apply its monitor layout just after autostart started us), so
        // also compare the monitor list now and then.
        if !rebuild && monitors_checked.elapsed() >= Duration::from_secs(MONITOR_CHECK_SECS) {
            monitors_checked = Instant::now();
            let now: Vec<Monitor> = monitors(&x.c, x.root, &screen);
            if now.iter().ne(outs.iter().map(|o| &o.mon)) {
                log("monitor layout changed");
                rebuild = true;
            }
        }
        if rebuild {
            continue;
        }
        if power_checked.elapsed() >= Duration::from_secs(30) {
            power_checked = Instant::now();
            on_battery = crate::power::on_battery();
        }
        if dpms_checked.map_or(true, |t| t.elapsed() >= Duration::from_secs(5)) {
            dpms_checked = Some(Instant::now());
            use x11rb::protocol::dpms::ConnectionExt as _;
            dpms_off =
                x.c.dpms_info()
                    .ok()
                    .and_then(|ck| ck.reply().ok())
                    .is_some_and(|i| i.state && i.power_level != x11rb::protocol::dpms::DPMSMode::ON);
        }
        let fps = if on_battery { cfg.battery_fps } else { cfg.fps };
        let now = crate::now();
        let t = crate::config::tick_time(now, fps);
        if t != last_t && !dpms_off {
            last_t = t;
            let st = scene.flare_status();
            if st != flare_status {
                if !st.is_empty() {
                    log(&st);
                }
                flare_status = st;
            }
            for o in outs.iter_mut() {
                let (g, _) = scene.grid(&o.prep.layout, t, &mut scratch);
                let (w, h) = (o.mon.w as u32, o.mon.h as u32);
                let mut cv = Canvas { width: w, height: h, stride: w, px: &mut o.px };
                let rects = match (&o.prev, o.full) {
                    (Some(prev), false) => {
                        let dirty = g.diff(prev, false);
                        // Runs of changed cells, unmerged: every pixel sent costs socket
                        // bandwidth, unlike Wayland damage hints. Merge only when the
                        // request count would get silly.
                        let runs = raster::dirty_rects(&o.prep.layout, &o.prep.atlas, &dirty);
                        let rects = if runs.len() > 300 { per_row(runs) } else { runs };
                        raster::render_rects(&g, &o.prep.layout, &o.prep.atlas, &mut cv, &rects);
                        rects
                    }
                    _ => {
                        raster::render_full(&g, &o.prep.layout, &o.prep.atlas, &mut cv);
                        vec![IRect { x: 0, y: 0, w: w as i32, h: h as i32 }]
                    }
                };
                o.full = false;
                o.prev = Some(g);
                let o_ref: &Out = o;
                for r in rects {
                    bytes += x.put(o_ref, r)?;
                }
            }
            x.c.flush().map_err(xerr)?;
            ticks += 1;
        }
        // Sleep until the next tick, but wake often enough for events.
        let next = ((now * fps).floor() + 1.0) / fps;
        let wait = (next - crate::now()).clamp(0.005, 0.1);
        std::thread::sleep(Duration::from_secs_f64(wait));
    }
    for o in &outs {
        let _ = x.c.destroy_window(o.win);
    }
    let _ = x.c.flush();
    if let Some(p) = &pid_path {
        let _ = std::fs::remove_file(p);
    }
    log(&format!(
        "exiting after {:.0}s: {ticks} ticks, {:.1} MB sent",
        started.elapsed().as_secs_f64(),
        bytes as f64 / 1e6
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_fit_the_server_limit() {
        // 256 KiB without BIG-REQUESTS, 16 MiB with it.
        assert_eq!(rows_per_request(262_140, 3840), 17);
        assert!(rows_per_request(16 << 20, 15_360) >= 270);
        assert_eq!(rows_per_request(100, 3840), 1);
    }

    #[test]
    fn rows_merge_into_one_span_each() {
        let r = |x, y, w, h| IRect { x, y, w, h };
        let v = per_row(vec![r(0, 0, 9, 17), r(90, 0, 18, 17), r(9, 17, 9, 17)]);
        assert_eq!(v, vec![r(0, 0, 108, 17), r(9, 17, 9, 17)]);
    }

    #[test]
    fn mirrored_and_tiny_monitors_are_dropped() {
        let m = |x, y, w, h| Monitor { x, y, w, h };
        let v = dedup_monitors(vec![m(0, 0, 1920, 1080), m(0, 0, 1920, 1080), m(1920, 0, 3840, 2160), m(0, 0, 10, 10)]);
        assert_eq!(v, vec![m(0, 0, 1920, 1080), m(1920, 0, 3840, 2160)]);
    }
}
