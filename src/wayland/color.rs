//! HDR via wp_color_management_v1 (staging, wayland-protocols >= 1.41).
//!
//! Per surface we watch the compositor's *preferred* image description
//! (surface feedback). When it is HDR (PQ/HLG transfer, or a target peak
//! well above reference white) and the compositor accepts parametric
//! PQ/BT.2020 descriptions and 10-bit shm buffers, the surface is tagged
//! with our own description (ST 2084 PQ, BT.2020 primaries, default
//! luminances => reference white 203 cd/m²) and rendered as 2:10:10:10.
//!
//! Palette colours map to reference white exactly, so the look matches SDR
//! (the compositor anchors reference white to its SDR white). Only cells
//! carrying an HDR `boost` (star twinkle peaks, ocean glint, lit atmosphere
//! rim) exceed it, up to `hdr.highlight_nits` and the display's target
//! maximum. SDR surfaces stay untagged sRGB, like every other SDR client.

use std::collections::HashMap;

use wayland_client::globals::GlobalList;
use wayland_client::protocol::{wl_shm, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_surface_feedback_v1::{self as fb, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::{self as cm, WpColorManagerV1},
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_info_v1::{self as info, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self as desc, WpImageDescriptionV1},
};

use crate::config::{HdrConfig, HdrMode};
use crate::palette::{bt709_to_bt2020, pq_encode, srgb_to_linear};
use crate::raster::IRect;

use super::{log, App};

/// Reference white implied by the PQ transfer function in the protocol.
pub const PQ_REFERENCE_NITS: f64 = 203.0;

#[derive(Default)]
struct Caps {
    done: bool,
    parametric: bool,
    pq: bool,
    hlg: bool,
    bt2020: bool,
    perceptual: bool,
}

pub struct ColorState {
    manager: Option<WpColorManagerV1>,
    caps: Caps,
    mode: HdrMode,
    highlight_nits: f64,
    /// 10-bit shm format to use, if the compositor offers one.
    pub format10: Option<wl_shm::Format>,
}

#[derive(Default, Debug, Clone)]
pub struct PreferredInfo {
    tf: Option<u32>,
    reference: Option<u32>,
    max: Option<u32>,
    target_max: Option<u32>,
}

pub struct SurfaceColor {
    surface: wl_surface::WlSurface,
    cm_surface: WpColorManagementSurfaceV1,
    feedback: WpColorManagementSurfaceFeedbackV1,
    info: PreferredInfo,
    ours: Option<WpImageDescriptionV1>,
    pub active: bool,
    pub format: wl_shm::Format,
    /// Highlight multiplier at boost = 255 (relative to reference white).
    peak_rel: f64,
    cache: HashMap<u32, u32>,
}

/// User data for image descriptions: which surface and why.
#[derive(Clone)]
pub enum DescPurpose {
    Preferred(wl_surface::WlSurface),
    Ours(wl_surface::WlSurface),
}

impl ColorState {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<App>, cfg: &HdrConfig) -> ColorState {
        let manager =
            if cfg.mode == HdrMode::Off { None } else { globals.bind::<WpColorManagerV1, App, ()>(qh, 1..=2, ()).ok() };
        ColorState {
            manager,
            caps: Caps::default(),
            mode: cfg.mode,
            highlight_nits: cfg.highlight_nits,
            format10: None,
        }
    }

    pub fn set_shm_formats(&mut self, formats: &[wl_shm::Format]) {
        self.format10 =
            [wl_shm::Format::Xrgb2101010, wl_shm::Format::Xbgr2101010].into_iter().find(|f| formats.contains(f));
    }

    pub fn surface(&self, s: &wl_surface::WlSurface, qh: &QueueHandle<App>) -> Option<SurfaceColor> {
        let m = self.manager.as_ref()?;
        let cm_surface = m.get_surface(s, qh, s.clone());
        let feedback = m.get_surface_feedback(s, qh, s.clone());
        feedback.get_preferred(qh, DescPurpose::Preferred(s.clone()));
        Some(SurfaceColor {
            surface: s.clone(),
            cm_surface,
            feedback,
            info: PreferredInfo::default(),
            ours: None,
            active: false,
            format: wl_shm::Format::Xrgb2101010,
            peak_rel: 1.0,
            cache: HashMap::new(),
        })
    }

    fn capable(&self) -> bool {
        self.caps.done && self.caps.parametric && self.caps.pq && self.caps.bt2020 && self.format10.is_some()
    }
}

impl PreferredInfo {
    fn is_hdr(&self) -> bool {
        const PQ: u32 = 11;
        const HLG: u32 = 13;
        if matches!(self.tf, Some(PQ) | Some(HLG)) {
            return true;
        }
        let reference = self.reference.unwrap_or(80) as f64;
        let peak = self.target_max.or(self.max).unwrap_or(0) as f64;
        peak > reference * 1.5
    }

    /// Display headroom above reference white, if known.
    fn headroom(&self) -> Option<f64> {
        let reference = self.reference? as f64;
        let peak = self.target_max.or(self.max)? as f64;
        (reference > 0.0).then(|| peak / reference)
    }
}

impl SurfaceColor {
    /// Convert the exact 8-bit SDR shadow (XRGB8888, boost in X) into
    /// 2:10:10:10 PQ BT.2020 for the given rects.
    pub fn convert(&mut self, src: &[u32], dst: &mut [u32], stride: u32, rects: &[IRect]) {
        let bgr = self.format == wl_shm::Format::Xbgr2101010;
        let peak = self.peak_rel;
        if self.cache.len() > 1 << 16 {
            self.cache.clear();
        }
        for r in rects {
            for y in r.y..r.y + r.h {
                let row = (y as u32 * stride) as usize;
                for x in r.x..r.x + r.w {
                    let i = row + x as usize;
                    let p = src[i];
                    dst[i] = *self.cache.entry(p).or_insert_with(|| encode_pixel(p, peak, bgr));
                }
            }
        }
    }
}

/// One XRGB8888(+boost) pixel -> X2R10G10B10 (or X2B10G10R10) PQ value.
pub fn encode_pixel(p: u32, peak_rel: f64, bgr: bool) -> u32 {
    let boost = (p >> 24) as f64 / 255.0;
    let c = [(p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF].map(|v| srgb_to_linear(v as f64 / 255.0));
    let c = bt709_to_bt2020(c);
    let gain = 1.0 + boost * (peak_rel - 1.0).max(0.0);
    let q = c.map(|v| (pq_encode(v.max(0.0) * PQ_REFERENCE_NITS * gain) * 1023.0).round() as u32);
    let (a, b) = if bgr { (q[2], q[0]) } else { (q[0], q[2]) };
    (3 << 30) | (a << 20) | (q[1] << 10) | b
}

impl App {
    /// Re-evaluate one surface after new preferred info or capabilities.
    fn color_evaluate(&mut self, surface: &wl_surface::WlSurface, qh: &QueueHandle<App>) {
        let Some(i) = self.find_surface(surface) else { return };
        let capable = self.color.capable();
        let mode = self.color.mode;
        let Some(sc) = self.outs[i].hdr.as_mut() else { return };
        let want = capable && (mode == HdrMode::Force || (mode == HdrMode::Auto && sc.info.is_hdr()));
        let headroom = sc.info.headroom();
        let peak_rel = {
            let wanted = self.color.highlight_nits / PQ_REFERENCE_NITS;
            match headroom {
                Some(h) => wanted.min(h).max(1.0),
                None => wanted.max(1.0),
            }
        };
        if (peak_rel - sc.peak_rel).abs() > 1e-6 {
            sc.peak_rel = peak_rel;
            sc.cache.clear();
        }
        if want && sc.ours.is_none() {
            let m = self.color.manager.as_ref().unwrap();
            let creator: WpImageDescriptionCreatorParamsV1 = m.create_parametric_creator(qh, ());
            creator.set_tf_named(cm::TransferFunction::St2084Pq);
            creator.set_primaries_named(cm::Primaries::Bt2020);
            sc.ours = Some(creator.create(qh, DescPurpose::Ours(surface.clone())));
            sc.format = self.color.format10.unwrap();
        } else if !want && (sc.active || sc.ours.is_some()) {
            sc.cm_surface.unset_image_description();
            if let Some(d) = sc.ours.take() {
                d.destroy();
            }
            sc.active = false;
            let name = self.outs[i].name.clone();
            log(&format!("{name}: SDR output, HDR highlights off"));
            self.restart_surface(qh, i);
        }
    }

    fn restart_surface(&mut self, qh: &QueueHandle<App>, i: usize) {
        let o = &mut self.outs[i];
        o.buffers.clear();
        o.shadow.clear();
        o.shown = None;
        let t = crate::config::tick_time(crate::now(), self.fps());
        self.draw(qh, i, t, true);
    }
}

impl Dispatch<WpColorManagerV1, ()> for App {
    fn event(app: &mut Self, _: &WpColorManagerV1, event: cm::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let caps = &mut app.color.caps;
        match event {
            cm::Event::SupportedFeature { feature: WEnum::Value(f) } => {
                if f == cm::Feature::Parametric {
                    caps.parametric = true;
                }
            }
            cm::Event::SupportedTfNamed { tf: WEnum::Value(tf) } => match tf {
                cm::TransferFunction::St2084Pq => caps.pq = true,
                cm::TransferFunction::Hlg => caps.hlg = true,
                _ => {}
            },
            cm::Event::SupportedPrimariesNamed { primaries: WEnum::Value(p) } => {
                if p == cm::Primaries::Bt2020 {
                    caps.bt2020 = true;
                }
            }
            cm::Event::SupportedIntent { render_intent: WEnum::Value(r) } => {
                if r == cm::RenderIntent::Perceptual {
                    caps.perceptual = true;
                }
            }
            cm::Event::Done => {
                caps.done = true;
                let formats: Vec<wl_shm::Format> = app.shm.formats().to_vec();
                app.color.set_shm_formats(&formats);
                let c = &app.color.caps;
                log(&format!(
                    "color management: parametric={} pq={} bt2020={} 10-bit shm={}",
                    c.parametric,
                    c.pq,
                    c.bt2020,
                    app.color.format10.is_some()
                ));
                let surfaces: Vec<_> =
                    app.outs.iter().filter(|o| o.hdr.is_some()).map(|o| o.role.wl_surface().clone()).collect();
                for s in surfaces {
                    app.color_evaluate(&s, qh);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WpColorManagementSurfaceV1, wl_surface::WlSurface> for App {
    fn event(
        _: &mut Self,
        _: &WpColorManagementSurfaceV1,
        _: <WpColorManagementSurfaceV1 as Proxy>::Event,
        _: &wl_surface::WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpColorManagementSurfaceFeedbackV1, wl_surface::WlSurface> for App {
    fn event(
        app: &mut Self,
        fbk: &WpColorManagementSurfaceFeedbackV1,
        event: fb::Event,
        surface: &wl_surface::WlSurface,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            fb::Event::PreferredChanged { .. } | fb::Event::PreferredChanged2 { .. }
                if app.find_surface(surface).is_some() =>
            {
                fbk.get_preferred(qh, DescPurpose::Preferred(surface.clone()));
            }
            _ => {}
        }
    }
}

impl Dispatch<WpImageDescriptionCreatorParamsV1, ()> for App {
    fn event(
        _: &mut Self,
        _: &WpImageDescriptionCreatorParamsV1,
        _: <WpImageDescriptionCreatorParamsV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpImageDescriptionV1, DescPurpose> for App {
    fn event(
        app: &mut Self,
        d: &WpImageDescriptionV1,
        event: desc::Event,
        purpose: &DescPurpose,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let ready = matches!(event, desc::Event::Ready { .. } | desc::Event::Ready2 { .. });
        match (purpose, ready, &event) {
            (DescPurpose::Preferred(s), true, _) => {
                d.get_information(qh, s.clone());
                d.destroy();
            }
            (DescPurpose::Ours(s), true, _) => {
                let Some(i) = app.find_surface(s) else { return };
                let perceptual = app.color.caps.perceptual;
                let name = app.outs[i].name.clone();
                if let Some(sc) = app.outs[i].hdr.as_mut() {
                    if sc.ours.as_ref() == Some(d) {
                        let intent = if perceptual { cm::RenderIntent::Perceptual } else { cm::RenderIntent::Relative };
                        sc.cm_surface.set_image_description(d, intent);
                        sc.active = true;
                        log(&format!(
                            "{name}: HDR output, PQ/BT.2020 10-bit with highlights up to {:.0} cd/m²",
                            sc.peak_rel * PQ_REFERENCE_NITS
                        ));
                    }
                }
                app.restart_surface(qh, i);
            }
            (DescPurpose::Preferred(_), false, desc::Event::Failed { msg, .. }) => {
                log(&format!("preferred image description unavailable: {msg}"));
            }
            (DescPurpose::Ours(s), false, desc::Event::Failed { msg, .. }) => {
                log(&format!("compositor rejected the PQ image description: {msg}; staying SDR"));
                if let Some(i) = app.find_surface(s) {
                    if let Some(sc) = app.outs[i].hdr.as_mut() {
                        sc.ours = None;
                        sc.active = false;
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WpImageDescriptionInfoV1, wl_surface::WlSurface> for App {
    fn event(
        app: &mut Self,
        _: &WpImageDescriptionInfoV1,
        event: info::Event,
        surface: &wl_surface::WlSurface,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let Some(i) = app.find_surface(surface) else { return };
        let Some(sc) = app.outs[i].hdr.as_mut() else { return };
        match event {
            info::Event::TfNamed { tf } => sc.info.tf = Some(u32::from(tf)),
            info::Event::Luminances { max_lum, reference_lum, .. } => {
                sc.info.max = Some(max_lum);
                sc.info.reference = Some(reference_lum);
            }
            info::Event::TargetLuminance { max_lum, .. } => sc.info.target_max = Some(max_lum),
            info::Event::Done => {
                let s = sc.surface.clone();
                let _ = &sc.feedback;
                app.color_evaluate(&s, qh);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_white_and_boost() {
        // SDR white -> 203 cd/m² -> PQ ~0.58 -> ~594 of 1023.
        let w = encode_pixel(0x00FF_FFFF, 2.0, false);
        let r = (w >> 20) & 0x3FF;
        assert!((590..=600).contains(&r), "{r}");
        // Full boost doubles luminance: strictly brighter.
        let wb = encode_pixel(0xFFFF_FFFF, 2.0, false);
        assert!(((wb >> 20) & 0x3FF) > r);
        // Background stays near black and channels are swapped for BGR.
        let bg = encode_pixel(0x000F_0E14, 2.0, false);
        let bgb = encode_pixel(0x000F_0E14, 2.0, true);
        assert_eq!((bg >> 20) & 0x3FF, bgb & 0x3FF);
        assert!(((bg >> 20) & 0x3FF) < 200);
    }

    #[test]
    fn hdr_detection() {
        let mut p = PreferredInfo::default();
        assert!(!p.is_hdr());
        p.tf = Some(11);
        assert!(p.is_hdr());
        let p = PreferredInfo { tf: Some(9), reference: Some(203), max: Some(1000), target_max: None };
        assert!(p.is_hdr());
        assert_eq!(p.headroom(), Some(1000.0 / 203.0));
        let p = PreferredInfo { tf: Some(9), reference: Some(80), max: Some(80), target_max: None };
        assert!(!p.is_hdr());
    }
}
