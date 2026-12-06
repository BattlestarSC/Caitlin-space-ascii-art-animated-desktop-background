//! Solar flares from NASA's DONKI (Space Weather Database Of Notifications,
//! Knowledge, Information), shown as aurorae on the planet.
//!
//! `animated-space-background fetch-flares` (run by a systemd user timer or cron) asks
//! `curl` for the last week of flares, keeps those that pass the filters'
//! raw ingredients (time, class, source longitude) and stores them in
//! `$XDG_CACHE_HOME/animated-space-background/flares.tsv`. The wallpaper processes only
//! read that file, so they never touch the network. No file: no aurorae.
//!
//! "Towards Earth" means the flare's source region is on the Earth-facing
//! solar disk, within `max_longitude` degrees of the central meridian
//! (DONKI `sourceLocation`, e.g. `S10E35`). Flares without a location were
//! seen by GOES in X-rays, so they are on the visible side; they count.
//!
//! An event is shown from the moment it could be known (the later of its
//! peak and its DONKI submission time) for a class-dependent time, so the
//! picture stays a pure function of the time and the cached list.

use std::path::PathBuf;

/// DONKI flare endpoint (no key needed). Since 2026-09-30 DONKI is served
/// from ccmc.gsfc.nasa.gov; the api.nasa.gov proxy no longer answers it.
pub const FLARE_URL: &str = "https://ccmc.gsfc.nasa.gov/DONKI-API/get/FLR";
/// Days of history fetched. An event is shown for at most ~22 h after it
/// becomes known, but DONKI entries can arrive up to ~1.5 days late.
const FETCH_DAYS: i64 = 7;
/// Largest response accepted (a busy week is ~30 kB).
const MAX_BYTES: u64 = 4 << 20;
/// e-folding time of the fade after the plateau.
const DECAY_SECS: f64 = 5400.0;

/// One flare, as stored in the cache.
#[derive(Clone, Debug, PartialEq)]
pub struct Flare {
    pub id: String,
    /// Unix seconds.
    pub begin: f64,
    pub peak: f64,
    pub submitted: f64,
    /// Peak 1–8 Å X-ray flux in W/m² (M1.0 = 1e-5, X1.0 = 1e-4).
    pub flux: f64,
    /// Heliographic longitude of the source region, degrees (east < 0), if known.
    pub lon: Option<f64>,
}

/// Aurora strength at one instant: `level` 0..1, `strong` 0..1 is the share
/// coming from X-class events (drawn with more pink and purple).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Activity {
    pub level: f64,
    pub strong: f64,
}

/// Which flares count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub min_flux: f64,
    pub max_longitude: f64,
}

impl Flare {
    /// When the wallpaper may first know about it.
    pub fn known_at(&self) -> f64 {
        self.peak.max(self.submitted)
    }

    /// How strongly it is drawn: 0.3 (C1) through 0.55 (M1) to 1.0 (X10+).
    pub fn strength(&self) -> f64 {
        0.3 + 0.7 * crate::palette::clamp01((self.flux.max(1e-12).log10() + 6.0) / 3.0)
    }

    /// Plateau length in seconds. A flare's aurora is drawn for about as
    /// long as the storm it could cause would last (artistic, not a
    /// forecast): 3 h for C class, 8 h for M class, 16 h for X class.
    fn hold(&self) -> f64 {
        if self.flux >= 1e-4 {
            16.0 * 3600.0
        } else if self.flux >= 1e-5 {
            8.0 * 3600.0
        } else {
            3.0 * 3600.0
        }
    }

    /// Envelope 0..1 at time t: 10 min rise, plateau, 90 min e-folding decay.
    pub fn envelope(&self, t: f64) -> f64 {
        let a = t - self.known_at();
        let hold = self.hold();
        if a < 0.0 {
            0.0
        } else if a < 600.0 {
            crate::noise::smoothstep(0.0, 600.0, a)
        } else if a < hold {
            1.0
        } else {
            let d = (a - hold) / DECAY_SECS;
            if d > 4.0 {
                0.0
            } else {
                (-d).exp()
            }
        }
    }

    pub fn passes(&self, f: &Filter) -> bool {
        self.flux >= f.min_flux && self.lon.map_or(true, |l| l.abs() <= f.max_longitude)
    }
}

/// Combined aurora strength of all passing flares at time t.
pub fn activity(flares: &[Flare], t: f64, f: &Filter) -> Activity {
    let mut dark = 1.0;
    let mut strong: f64 = 0.0;
    for fl in flares.iter().filter(|x| x.passes(f)) {
        let e = fl.envelope(t);
        if e <= 0.0 {
            continue;
        }
        dark *= 1.0 - fl.strength() * e;
        if fl.flux >= 1e-4 {
            strong = strong.max(e);
        }
    }
    Activity { level: 1.0 - dark, strong }
}

/// "M1.0" -> 1e-5. Letters A, B, C, M, X; X may exceed 9.9 (X28).
pub fn parse_class(s: &str) -> Option<f64> {
    let s = s.trim();
    let mut ch = s.chars();
    let base = match ch.next()?.to_ascii_uppercase() {
        'A' => 1e-8,
        'B' => 1e-7,
        'C' => 1e-6,
        'M' => 1e-5,
        'X' => 1e-4,
        _ => return None,
    };
    let rest = ch.as_str();
    let k: f64 = if rest.is_empty() { 1.0 } else { rest.parse().ok()? };
    (k.is_finite() && k > 0.0).then_some(base * k)
}

/// Inverse of `parse_class` for messages: 3.4e-5 -> "M3.4".
pub fn class_name(flux: f64) -> String {
    for (letter, base) in [('X', 1e-4), ('M', 1e-5), ('C', 1e-6), ('B', 1e-7)] {
        if flux >= base * 0.9999 {
            return format!("{letter}{:.1}", flux / base);
        }
    }
    format!("A{:.1}", flux / 1e-8)
}

/// "S10E35" -> -35 (east of the central meridian is negative), "N08W51" -> 51.
pub fn parse_longitude(s: &str) -> Option<f64> {
    let s = s.trim().to_ascii_uppercase();
    let i = s.find(['E', 'W'])?;
    let (head, tail) = s.split_at(i);
    if !(head.starts_with('N') || head.starts_with('S')) || head[1..].parse::<f64>().is_err() {
        return None;
    }
    let v: f64 = tail[1..].parse().ok()?;
    Some(if tail.starts_with('E') { -v } else { v })
}

/// "2026-12-03T05:03Z" (also with seconds) -> Unix seconds.
pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim().strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut tp = time.split(':').map(|x| x.parse::<f64>());
    let (hh, mm) = (tp.next()?.ok()?, tp.next()?.ok()?);
    let ss = tp.next().and_then(|r| r.ok()).unwrap_or(0.0);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(0.0..24.0).contains(&hh) || !(0.0..60.0).contains(&mm) {
        return None;
    }
    Some(days_from_civil(y, m as u32, day as u32) as f64 * 86_400.0 + hh * 3600.0 + mm * 60.0 + ss)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Donki {
    #[serde(rename = "flrID", default)]
    flr_id: Option<String>,
    begin_time: Option<String>,
    peak_time: Option<String>,
    submission_time: Option<String>,
    class_type: Option<String>,
    source_location: Option<String>,
}

/// Parse a DONKI FLR JSON array. Entries without a usable time or class are
/// skipped; an empty array (a quiet week) is valid.
pub fn parse_donki(json: &str) -> Result<Vec<Flare>, String> {
    let raw: Vec<Donki> = serde_json::from_str(json).map_err(|e| format!("DONKI answer is not a flare list: {e}"))?;
    let mut out = Vec::new();
    for d in raw {
        let Some(flux) = d.class_type.as_deref().and_then(parse_class) else { continue };
        let Some(begin) = d.begin_time.as_deref().and_then(parse_time) else { continue };
        let peak = d.peak_time.as_deref().and_then(parse_time).unwrap_or(begin);
        let submitted = d.submission_time.as_deref().and_then(parse_time).unwrap_or(peak);
        let lon = d.source_location.as_deref().and_then(parse_longitude);
        let id: String = d.flr_id.unwrap_or_default().chars().filter(|c| c.is_ascii_graphic()).take(64).collect();
        out.push(Flare { id, begin, peak, submitted, flux, lon });
    }
    out.sort_by(|a, b| a.known_at().total_cmp(&b.known_at()));
    Ok(out)
}

const TSV_HEADER: &str = "# animated-space-background flares v1: id begin peak submitted flux lon";

pub fn encode_tsv(flares: &[Flare]) -> String {
    let mut s = String::from(TSV_HEADER);
    s.push('\n');
    for f in flares {
        let lon = f.lon.map(|l| l.to_string()).unwrap_or_else(|| "-".into());
        s.push_str(&format!("{}\t{}\t{}\t{}\t{:e}\t{}\n", f.id, f.begin, f.peak, f.submitted, f.flux, lon));
    }
    s
}

pub fn decode_tsv(text: &str) -> Result<Vec<Flare>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(TSV_HEADER) {
        return Err("not a flares cache (unknown header)".into());
    }
    let mut out = Vec::new();
    for (n, line) in lines.enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        let bad = || format!("line {}: malformed", n + 2);
        if f.len() != 6 {
            return Err(bad());
        }
        let num = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(bad);
        out.push(Flare {
            id: f[0].to_string(),
            begin: num(f[1])?,
            peak: num(f[2])?,
            submitted: num(f[3])?,
            flux: num(f[4])?,
            lon: if f[5] == "-" { None } else { Some(num(f[5])?) },
        });
    }
    Ok(out)
}

pub fn cache_path() -> Option<PathBuf> {
    crate::clouds::cache_dir().map(|d| d.join("flares.tsv"))
}

/// The query URL for the `FETCH_DAYS` days up to and including `now`'s UTC date.
pub fn query_url(base: &str, now: f64) -> String {
    let today = (now / 86_400.0).floor() as i64;
    let date = |days: i64| {
        let (y, m, d) = crate::scene::visitors::civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    };
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}startDate={}&endDate={}", date(today - FETCH_DAYS + 1), date(today))
}

/// `fetch-flares`: download, parse and cache. Returns a one-line summary.
pub fn fetch(url: &str, filter: &Filter) -> Result<String, String> {
    let dir = crate::clouds::cache_dir().ok_or("neither XDG_CACHE_HOME nor HOME is set")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let json = if let Some(p) = url.strip_prefix("file://") {
        std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?
    } else {
        download(&query_url(url, now))?
    };
    let flares = parse_donki(&json)?;
    let out = dir.join("flares.tsv");
    crate::export::write_atomic(&out, encode_tsv(&flares).as_bytes()).map_err(|e| format!("{}: {e}", out.display()))?;
    let shown: Vec<&Flare> = flares.iter().filter(|f| f.passes(filter)).collect();
    let biggest = shown.iter().map(|f| f.flux).fold(0.0, f64::max);
    let active = activity(&flares, now, filter);
    Ok(format!(
        "flares: wrote {} ({} flares in {FETCH_DAYS} days, {} pass the filter{}; aurora now {:.0} %)",
        out.display(),
        flares.len(),
        shown.len(),
        if biggest > 0.0 { format!(", largest {}", class_name(biggest)) } else { String::new() },
        active.level * 100.0
    ))
}

fn download(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--max-time", "60"])
        .args(["--retry", "2", "--max-filesize", &MAX_BYTES.to_string()])
        .arg(url)
        .output();
    match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("curl not found: install curl".to_string()),
        Err(e) => Err(format!("curl: {e}")),
        Ok(o) if !o.status.success() => {
            Err(format!("curl failed ({}) for {url}: {}", o.status, String::from_utf8_lossy(&o.stderr).trim()))
        }
        Ok(o) => String::from_utf8(o.stdout).map_err(|_| "DONKI answer is not UTF-8".to_string()),
    }
}

/// The cached list, if any, with a one-line status for logs and `check`.
pub fn load_cached() -> (Vec<Flare>, String) {
    let Some(p) = cache_path() else { return (Vec::new(), "no flares: neither XDG_CACHE_HOME nor HOME is set".into()) };
    match std::fs::read_to_string(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            (Vec::new(), format!("no flares: no {} (run `animated-space-background fetch-flares`)", p.display()))
        }
        Err(e) => (Vec::new(), format!("no flares: {}: {e}", p.display())),
        Ok(text) => match decode_tsv(&text) {
            Ok(v) => {
                let age = std::fs::metadata(&p)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|m| m.elapsed().ok())
                    .map(|d| d.as_secs_f64() / 3600.0)
                    .unwrap_or(0.0);
                let n = v.len();
                (v, format!("flares from {} ({n} events, {age:.1} h old)", p.display()))
            }
            Err(e) => (Vec::new(), format!("no flares: {}: {e}", p.display())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trimmed from a real DONKI answer (2026-10-10 .. 2026-12-03).
    const SAMPLE: &str = r#"[
      {"flrID":"2026-10-10T14:58:00-FLR-001","catalog":"M2M_CATALOG","instruments":[{"displayName":"GOES-P: EXIS 1.0-8.0"}],
       "beginTime":"2026-10-10T14:58Z","peakTime":"2026-10-10T15:10Z","endTime":"2026-10-10T15:20Z","classType":"M6.4",
       "sourceLocation":"N08W54","activeRegionNum":14549,"note":"","link":"https://example.invalid/","linkedEvents":
       [{"activityID":"2026-10-10T16:15:00-CME-001"}],"sentNotifications":null,"submissionTime":"2026-10-10T15:25Z","versionId":3},
      {"flrID":"2026-11-19T13:14:00-FLR-001","beginTime":"2026-11-19T13:14Z","peakTime":"2026-11-19T13:24Z",
       "endTime":null,"classType":"M2.4","sourceLocation":"S20W100","submissionTime":"2026-11-20T15:58Z"},
      {"flrID":"2026-11-26T04:58:00-FLR-001","beginTime":"2026-11-26T04:58Z","peakTime":"2026-11-26T05:07Z",
       "classType":"B6.4","sourceLocation":"S12E90","submissionTime":"2026-11-27T18:21Z"},
      {"flrID":"2026-12-03T05:03:00-FLR-001","beginTime":"2026-12-03T05:03Z","peakTime":"2026-12-03T05:20Z",
       "classType":"M1.0","sourceLocation":"","submissionTime":"2026-12-03T12:48Z"},
      {"flrID":"broken","beginTime":"yesterday","classType":"M1.0"}
    ]"#;

    const F: Filter = Filter { min_flux: 1e-5, max_longitude: 70.0 };
    const DEFAULT: Filter = Filter { min_flux: 1e-6, max_longitude: 90.0 };

    #[test]
    fn classes_locations_and_times() {
        assert_eq!(parse_class("M1.0"), Some(1e-5));
        assert!((parse_class("X28").unwrap() - 28e-4).abs() < 1e-12);
        assert_eq!(parse_class("Q1"), None);
        assert_eq!(parse_class(""), None);
        assert_eq!(class_name(6.4e-5), "M6.4");
        assert_eq!(class_name(2.0e-4), "X2.0");
        assert_eq!(parse_longitude("S10E35"), Some(-35.0));
        assert_eq!(parse_longitude("N08W51"), Some(51.0));
        assert_eq!(parse_longitude(""), None);
        assert_eq!(parse_longitude("W10"), None);
        assert_eq!(parse_time("2026-11-11T00:00Z"), Some(crate::scene::DEFAULT_EPOCH));
        assert_eq!(parse_time("2026-11-11T00:00:30Z"), Some(crate::scene::DEFAULT_EPOCH + 30.0));
        assert_eq!(parse_time("2026-11-11 00:00"), None);
    }

    #[test]
    fn donki_sample_parses_and_round_trips() {
        let v = parse_donki(SAMPLE).unwrap();
        assert_eq!(v.len(), 4, "the broken entry is skipped");
        assert_eq!(v[0].lon, Some(54.0));
        assert_eq!(v[3].lon, None);
        assert_eq!(decode_tsv(&encode_tsv(&v)).unwrap(), v);
        assert!(parse_donki("{\"error\":1}").is_err());
        assert_eq!(parse_donki("[]").unwrap(), vec![]);
        assert!(decode_tsv("hello\n").is_err());
    }

    #[test]
    fn filter_keeps_earth_facing_m_and_x() {
        let v = parse_donki(SAMPLE).unwrap();
        let ids: Vec<&str> = v.iter().filter(|f| f.passes(&F)).map(|f| f.id.as_str()).collect();
        // W100 is behind the limb, B6.4 is too weak, the location-less M1.0 counts.
        assert_eq!(ids, ["2026-10-10T14:58:00-FLR-001", "2026-12-03T05:03:00-FLR-001"]);
    }

    #[test]
    fn shown_from_when_known_then_fades() {
        let v = parse_donki(SAMPLE).unwrap();
        let m1 = &v[3];
        // Submitted 7.5 h after the peak: nothing before that.
        assert_eq!(activity(&v, m1.peak + 3600.0, &F).level, 0.0);
        let k = m1.known_at();
        assert!(activity(&v, k + 1800.0, &F).level > 0.5);
        assert!(activity(&v, k + 1800.0, &F).strong == 0.0);
        let late = activity(&v, k + 8.0 * 3600.0 + 4.0 * DECAY_SECS + 1.0, &F);
        assert_eq!(late.level, 0.0);
        // Monotonic decay after the plateau.
        let a = activity(&v, k + 9.0 * 3600.0, &F).level;
        let b = activity(&v, k + 10.0 * 3600.0, &F).level;
        assert!(a > b && b > 0.0);
    }

    #[test]
    fn default_filter_counts_c_class_on_the_whole_visible_disk() {
        let v = parse_donki(SAMPLE).unwrap();
        let c = Flare { id: "c".into(), begin: 0.0, peak: 0.0, submitted: 0.0, flux: 2e-6, lon: Some(85.0) };
        assert!(c.passes(&DEFAULT) && !c.passes(&F));
        assert!(!v[1].passes(&DEFAULT), "W100 is behind the limb");
        assert!(!v[2].passes(&DEFAULT), "B class is too weak");
        let a = activity(std::slice::from_ref(&c), 3600.0, &DEFAULT);
        assert!(a.level > 0.3 && a.level < 0.5, "{a:?}");
    }

    #[test]
    fn x_class_is_strong() {
        let x = Flare { id: "x".into(), begin: 0.0, peak: 0.0, submitted: 0.0, flux: 2e-4, lon: Some(-10.0) };
        let a = activity(std::slice::from_ref(&x), 3600.0, &F);
        assert!(a.level > 0.7 && a.strong == 1.0, "{a:?}");
    }

    #[test]
    fn query_covers_the_last_week() {
        let u = query_url(FLARE_URL, crate::scene::DEFAULT_EPOCH + 3600.0);
        assert_eq!(u, format!("{FLARE_URL}?startDate=2026-11-05&endDate=2026-11-11"));
    }
}
