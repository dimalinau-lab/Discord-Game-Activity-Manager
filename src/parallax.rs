use std::time::Instant;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

const OBSIDIAN_LAYER_BYTES: [&[u8]; 4] = [
    include_bytes!("../assets/parallax/L1.png"),
    include_bytes!("../assets/parallax/L2.png"),
    include_bytes!("../assets/parallax/L3.png"),
    include_bytes!("../assets/parallax/L4.png"),
];

const ZZZ_PHOENIX_LAYER_BYTES: [&[u8]; 4] = [
    include_bytes!("../assets/parallax_zzz/L1.png"),
    include_bytes!("../assets/parallax_zzz/L2.png"),
    include_bytes!("../assets/parallax_zzz/L3.png"),
    include_bytes!("../assets/parallax_zzz/L4.png"),
];

const TSARITSA_LAYER_BYTES: [&[u8]; 4] = [
    include_bytes!("../assets/parallax_tsaritsa/L1.png"),
    include_bytes!("../assets/parallax_tsaritsa/L2.png"),
    include_bytes!("../assets/parallax_tsaritsa/L3.png"),
    include_bytes!("../assets/parallax_tsaritsa/L4.png"),
];

const KAY_LAYER_BYTES: [&[u8]; 4] = [
    include_bytes!("../assets/parallax_kay/L1.png"),
    include_bytes!("../assets/parallax_kay/L2.png"),
    include_bytes!("../assets/parallax_kay/L3.png"),
    include_bytes!("../assets/parallax_kay/L4.png"),
];

const LAYER_ASPECT: f32 = 16.0 / 9.0;
const OVERSCAN: f32 = 1.10;
const UV_FULL: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

#[derive(PartialEq, Eq, Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub enum ParallaxTheme {
    Off,
    #[default]
    ObsidianPhoenix,
    ZzzPhoenix,
    Tsaritsa,
    EndfieldKay,
}

impl ParallaxTheme {
    pub fn is_enabled(self) -> bool {
        self != Self::Off
    }

    fn slot_index(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::ObsidianPhoenix => Some(0),
            Self::ZzzPhoenix => Some(1),
            Self::Tsaritsa => Some(2),
            Self::EndfieldKay => Some(3),
        }
    }

    fn layer_bytes(self) -> Option<&'static [&'static [u8]; 4]> {
        match self {
            Self::Off => None,
            Self::ObsidianPhoenix => Some(&OBSIDIAN_LAYER_BYTES),
            Self::ZzzPhoenix => Some(&ZZZ_PHOENIX_LAYER_BYTES),
            Self::Tsaritsa => Some(&TSARITSA_LAYER_BYTES),
            Self::EndfieldKay => Some(&KAY_LAYER_BYTES),
        }
    }

    fn layer_specs(self) -> &'static [LayerSpec; 4] {
        match self {
            Self::Off | Self::ObsidianPhoenix => &OBSIDIAN_SPECS,
            Self::ZzzPhoenix => &ZZZ_PHOENIX_SPECS,
            Self::Tsaritsa => &TSARITSA_SPECS,
            Self::EndfieldKay => &ENDFIELD_KAY_SPECS,
        }
    }

    /// Возвращает прозрачности карточек/панелей для читаемого контраста поверх выбранного фона.
    pub fn card_surface_colors(self, hovered: bool) -> Color32 {
        match self {
            Self::ZzzPhoenix => {
                if hovered {
                    Color32::from_rgba_unmultiplied(16, 14, 20, 168)
                } else {
                    Color32::from_rgba_unmultiplied(8, 7, 11, 134)
                }
            }
            Self::EndfieldKay => {
                if hovered {
                    Color32::from_rgba_unmultiplied(12, 18, 15, 168)
                } else {
                    Color32::from_rgba_unmultiplied(6, 10, 8, 134)
                }
            }
            Self::ObsidianPhoenix => {
                if hovered {
                    Color32::from_rgba_unmultiplied(16, 20, 29, 204)
                } else {
                    Color32::from_rgba_unmultiplied(8, 10, 15, 178)
                }
            }
            Self::Tsaritsa => {
                if hovered {
                    Color32::from_rgba_unmultiplied(14, 20, 32, 204)
                } else {
                    Color32::from_rgba_unmultiplied(7, 10, 16, 178)
                }
            }
            Self::Off => {
                if hovered {
                    crate::theme::BG_SURFACE_HOVER
                } else {
                    crate::theme::BG_SURFACE
                }
            }
        }
    }

    pub fn quest_panel_fill(self) -> Color32 {
        match self {
            Self::ZzzPhoenix => Color32::from_rgba_unmultiplied(8, 6, 10, 102),
            Self::EndfieldKay => Color32::from_rgba_unmultiplied(6, 10, 8, 104),
            Self::ObsidianPhoenix => Color32::from_rgba_unmultiplied(6, 8, 12, 138),
            Self::Tsaritsa => Color32::from_rgba_unmultiplied(6, 9, 15, 142),
            Self::Off => crate::theme::BG_SURFACE,
        }
    }

    pub fn quest_card_fill(self) -> Color32 {
        match self {
            Self::ZzzPhoenix => Color32::from_rgba_unmultiplied(8, 7, 12, 142),
            Self::EndfieldKay => Color32::from_rgba_unmultiplied(6, 11, 9, 142),
            Self::ObsidianPhoenix => Color32::from_rgba_unmultiplied(8, 10, 16, 182),
            Self::Tsaritsa => Color32::from_rgba_unmultiplied(7, 10, 18, 184),
            Self::Off => crate::theme::BG_INPUT,
        }
    }
}

struct LayerSpec {
    amp_x: f32,
    amp_y: f32,
    bob_amp: f32,
    bob_freq: f32,
    scroll_weight: f32,
    alpha: u8,
}

const OBSIDIAN_SPECS: [LayerSpec; 4] = [
    LayerSpec { amp_x: 6.0, amp_y: 4.0, bob_amp: 0.0, bob_freq: 0.0, scroll_weight: 0.15, alpha: 115 },
    LayerSpec { amp_x: 15.0, amp_y: 9.0, bob_amp: 0.0, bob_freq: 0.0, scroll_weight: 0.40, alpha: 145 },
    LayerSpec { amp_x: 26.0, amp_y: 15.0, bob_amp: 4.5, bob_freq: 0.85, scroll_weight: 0.72, alpha: 190 },
    LayerSpec { amp_x: 38.0, amp_y: 22.0, bob_amp: 2.5, bob_freq: 1.15, scroll_weight: 1.00, alpha: 205 },
];

const ZZZ_PHOENIX_SPECS: [LayerSpec; 4] = [
    LayerSpec { amp_x: 7.0, amp_y: 4.5, bob_amp: 0.0, bob_freq: 0.0, scroll_weight: 0.15, alpha: 155 },
    LayerSpec { amp_x: 16.0, amp_y: 10.0, bob_amp: 1.8, bob_freq: 0.65, scroll_weight: 0.42, alpha: 190 },
    LayerSpec { amp_x: 28.0, amp_y: 16.0, bob_amp: 5.0, bob_freq: 0.90, scroll_weight: 0.74, alpha: 230 },
    LayerSpec { amp_x: 42.0, amp_y: 24.0, bob_amp: 3.0, bob_freq: 1.20, scroll_weight: 1.00, alpha: 225 },
];

const TSARITSA_SPECS: [LayerSpec; 4] = [
    LayerSpec { amp_x: 6.0, amp_y: 4.0, bob_amp: 0.0, bob_freq: 0.0, scroll_weight: 0.15, alpha: 118 },
    LayerSpec { amp_x: 15.0, amp_y: 9.0, bob_amp: 1.4, bob_freq: 0.55, scroll_weight: 0.40, alpha: 145 },
    LayerSpec { amp_x: 25.0, amp_y: 14.0, bob_amp: 3.8, bob_freq: 0.75, scroll_weight: 0.70, alpha: 178 },
    LayerSpec { amp_x: 40.0, amp_y: 22.0, bob_amp: 2.8, bob_freq: 1.15, scroll_weight: 1.00, alpha: 198 },
];

const ENDFIELD_KAY_SPECS: [LayerSpec; 4] = [
    LayerSpec { amp_x: 7.0, amp_y: 4.5, bob_amp: 0.0, bob_freq: 0.0, scroll_weight: 0.15, alpha: 150 },
    LayerSpec { amp_x: 16.0, amp_y: 10.0, bob_amp: 1.8, bob_freq: 0.65, scroll_weight: 0.42, alpha: 188 },
    LayerSpec { amp_x: 28.0, amp_y: 16.0, bob_amp: 5.0, bob_freq: 0.90, scroll_weight: 0.74, alpha: 228 },
    LayerSpec { amp_x: 42.0, amp_y: 24.0, bob_amp: 3.0, bob_freq: 1.20, scroll_weight: 1.00, alpha: 222 },
];

/// Управляет ленивой загрузкой и рендерингом 4-слойного 2.5D RGBA-параллакса по темам.
#[derive(Default)]
pub struct ParallaxBackdrop {
    textures: [Option<[egui::TextureHandle; 4]>; 4],
    load_failed: [bool; 4],
    smooth_nx: f32,
    smooth_ny: f32,
    last_frame: Option<Instant>,
}

impl ParallaxBackdrop {
    fn ensure_textures(&mut self, ctx: &egui::Context, theme: ParallaxTheme) -> Option<usize> {
        let slot_idx = theme.slot_index()?;
        if self.load_failed[slot_idx] {
            return None;
        }
        if self.textures[slot_idx].is_none() {
            let bytes_arr = theme.layer_bytes()?;
            let mut loaded: Vec<egui::TextureHandle> = Vec::with_capacity(4);
            for (idx, bytes) in bytes_arr.iter().enumerate() {
                let Ok(img) = image::load_from_memory(bytes) else {
                    self.load_failed[slot_idx] = true;
                    return None;
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                loaded.push(ctx.load_texture(
                    format!("artcraft_parallax_t{}_l{}", slot_idx, idx + 1),
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
            if let Ok(arr) = loaded.try_into() {
                self.textures[slot_idx] = Some(arr);
            } else {
                self.load_failed[slot_idx] = true;
                return None;
            }
        }
        Some(slot_idx)
    }

    /// Отрисовывает 2.5D-сцену выбранной темы внутри `rect` с реакцией на курсор, время и скролл.
    pub fn render(
        &mut self,
        theme: ParallaxTheme,
        ctx: &egui::Context,
        painter: &egui::Painter,
        rect: Rect,
        scroll_offset_y: f32,
    ) {
        if !theme.is_enabled() || rect.width() <= 4.0 || rect.height() <= 4.0 {
            return;
        }

        let Some(slot_idx) = self.ensure_textures(ctx, theme) else {
            return;
        };

        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().min(0.05))
            .unwrap_or(1.0 / 60.0);
        self.last_frame = Some(now);

        let (target_nx, target_ny) = ctx.input(|i| {
            if let Some(pos) = i.pointer.hover_pos() {
                let half_w = (rect.width() * 0.5).max(1.0);
                let half_h = (rect.height() * 0.5).max(1.0);
                let center = rect.center();
                (
                    ((pos.x - center.x) / half_w).clamp(-1.0, 1.0),
                    ((pos.y - center.y) / half_h).clamp(-1.0, 1.0),
                )
            } else {
                (0.0, 0.0)
            }
        });

        let alpha_smooth = 1.0 - (-dt * 8.5).exp();
        self.smooth_nx += (target_nx - self.smooth_nx) * alpha_smooth;
        self.smooth_ny += (target_ny - self.smooth_ny) * alpha_smooth;

        let t = ctx.input(|i| i.time) as f32;
        let idle_x = (t * 0.45).sin() * 0.16;
        let idle_y = (t * 0.35).cos() * 0.14;
        let cam_x = (self.smooth_nx + idle_x).clamp(-1.15, 1.15);
        let cam_y = (self.smooth_ny + idle_y).clamp(-1.15, 1.15);

        let avail_aspect = rect.width() / rect.height();
        let (base_w, base_h) = if avail_aspect > LAYER_ASPECT {
            let w = rect.width() * OVERSCAN;
            (w, w / LAYER_ASPECT)
        } else {
            let h = rect.height() * OVERSCAN;
            (h * LAYER_ASPECT, h)
        };

        let max_shift_x = ((base_w - rect.width()) * 0.5).max(0.0);
        let max_shift_y = ((base_h - rect.height()) * 0.5).max(0.0);
        let scroll_phase = (scroll_offset_y * 0.0022).tanh();

        let clipped = painter.with_clip_rect(rect);
        let center = rect.center();
        let Some(textures) = self.textures[slot_idx].as_ref() else {
            return;
        };
        let specs = theme.layer_specs();

        for (idx, (tex, spec)) in textures.iter().zip(specs.iter()).enumerate() {
            let bob = if spec.bob_amp > 0.0 {
                (t * spec.bob_freq + idx as f32 * 0.7).sin() * spec.bob_amp
            } else {
                0.0
            };

            let raw_dx = -cam_x * spec.amp_x;
            let raw_dy = -cam_y * spec.amp_y + bob - scroll_phase * (spec.scroll_weight * 14.0);

            let (dx, dy) = if idx == 0 {
                (
                    raw_dx.clamp(-max_shift_x, max_shift_x),
                    raw_dy.clamp(-max_shift_y, max_shift_y),
                )
            } else {
                (raw_dx, raw_dy)
            };

            let layer_rect = Rect::from_center_size(
                Pos2::new(center.x + dx, center.y + dy),
                Vec2::new(base_w, base_h),
            );
            clipped.image(
                tex.id(),
                layer_rect,
                UV_FULL,
                Color32::from_rgba_unmultiplied(255, 255, 255, spec.alpha),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_parallax_layers_decode_as_rgba_with_alpha() {
        for (theme_name, layers) in [
            ("ObsidianPhoenix", &OBSIDIAN_LAYER_BYTES),
            ("ZzzPhoenix", &ZZZ_PHOENIX_LAYER_BYTES),
            ("Tsaritsa", &TSARITSA_LAYER_BYTES),
            ("EndfieldKay", &KAY_LAYER_BYTES),
        ] {
            for (idx, bytes) in layers.iter().enumerate() {
                let img = image::load_from_memory(bytes).unwrap_or_else(|e| {
                    panic!("{} L{} failed to decode: {}", theme_name, idx + 1, e)
                });
                let rgba = img.to_rgba8();
                assert_eq!(rgba.dimensions(), (960, 540));
                if idx > 0 {
                    let has_transparent = rgba.pixels().any(|p| p[3] == 0);
                    assert!(
                        has_transparent,
                        "{} L{} must contain transparent alpha pixels",
                        theme_name,
                        idx + 1
                    );
                }
            }
        }
    }
}
