//! `animated-space-background term`: the animation in a 24-bit colour terminal, using the
//! terminal's own character cells as the grid. Only changed cells are
//! rewritten each tick. Works on a Linux VT with truecolor-capable consoles
//! too, which makes it usable as a TTY screensaver.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::grid::Grid;
use crate::scene::layout::Layout;
use crate::scene::{Scene, Scratch};

fn term_size() -> (u32, u32) {
    match rustix::termios::tcgetwinsize(rustix::stdio::stdout()) {
        Ok(ws) if ws.ws_col > 0 && ws.ws_row > 0 => (ws.ws_col as u32, ws.ws_row as u32),
        _ => (
            std::env::var("COLUMNS").ok().and_then(|v| v.parse().ok()).unwrap_or(160),
            std::env::var("LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(48),
        ),
    }
}

pub fn run(scene: &Scene, fps: f64, once: bool) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    let resized = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM, signal_hook::consts::SIGHUP] {
        signal_hook::flag::register(sig, Arc::clone(&stop)).map_err(|e| e.to_string())?;
    }
    signal_hook::flag::register(signal_hook::consts::SIGWINCH, Arc::clone(&resized)).map_err(|e| e.to_string())?;

    let mut out = std::io::BufWriter::with_capacity(1 << 16, std::io::stdout().lock());
    let mut scratch = Scratch::default();
    if once {
        let (cols, rows) = term_size();
        let l = Layout::virtual_grid(cols, rows.saturating_sub(1).max(10), 9, 17);
        let (g, _) = scene.grid(&l, crate::now(), &mut scratch);
        out.write_all(crate::export::ansi(&g).as_bytes()).map_err(|e| e.to_string())?;
        return out.flush().map_err(|e| e.to_string());
    }
    // Alternate screen, hide cursor, clear with the Quasar background.
    let _ = write!(out, "\x1b[?1049h\x1b[?25l\x1b[48;2;15;14;20m\x1b[2J");
    let mut prev: Option<Grid> = None;
    let mut layout: Option<Layout> = None;
    let period = Duration::from_secs_f64(1.0 / fps.clamp(0.2, 10.0));
    let result = (|| -> std::io::Result<()> {
        while !stop.load(Ordering::Relaxed) {
            let start = Instant::now();
            if layout.is_none() || resized.swap(false, Ordering::Relaxed) {
                let (cols, rows) = term_size();
                layout = Some(Layout::virtual_grid(cols, rows.max(10), 9, 17));
                prev = None;
                write!(out, "\x1b[48;2;15;14;20m\x1b[2J")?;
            }
            let l = layout.as_ref().unwrap();
            let t = crate::config::tick_time(crate::now(), fps);
            let (g, _) = scene.grid(l, t, &mut scratch);
            let mut last_rgb = None;
            for row in 0..g.rows {
                for col in 0..g.cols {
                    let c = g.get(col, row);
                    if let Some(p) = &prev {
                        if p.get(col, row) == c {
                            continue;
                        }
                    } else if c.is_empty() {
                        continue;
                    }
                    write!(out, "\x1b[{};{}H", row + 1, col + 1)?;
                    if last_rgb != Some(c.rgb) {
                        write!(out, "\x1b[38;2;{};{};{}m", c.rgb[0], c.rgb[1], c.rgb[2])?;
                        last_rgb = Some(c.rgb);
                    }
                    out.write_all(&[c.glyph])?;
                }
            }
            out.flush()?;
            prev = Some(g);
            let el = start.elapsed();
            if el < period {
                // Sleep in short slices so signals are noticed promptly.
                let mut left = period - el;
                while left > Duration::ZERO && !stop.load(Ordering::Relaxed) && !resized.load(Ordering::Relaxed) {
                    let s = left.min(Duration::from_millis(100));
                    std::thread::sleep(s);
                    left = left.saturating_sub(s);
                }
            }
        }
        Ok(())
    })();
    let _ = write!(out, "\x1b[0m\x1b[2J\x1b[?25h\x1b[?1049l");
    let _ = out.flush();
    result.map_err(|e| e.to_string())
}
