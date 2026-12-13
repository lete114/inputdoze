//! Theme tokens matching the UI prototype and its design-token export.
//!
//! The palette is Tailwind's slate with an indigo accent. CPUI's [`Theme`]
//! exposes every token as a public field, so we start from its light or dark
//! base and override the colors, font sizes, radii and control heights to the
//! token values. The semantic tints (success, warning, error) are not CPUI
//! tokens, so they live in [`Tokens`] alongside the palette and follow the
//! same light/dark split as the design tokens.

use cpui::{Color, Theme};

/// InputDoze brand accent (prototype `--primary`, light).
pub const ACCENT: Color = Color::hex(0x6366F1);

/// The prototype's `opacity.disabled`: a blocked control fades to 45% so it
/// reads as unavailable before you reach for it.
pub const OPACITY_DISABLED: f32 = 0.45;

/// Semantic colors CPUI's [`Theme`] has no slot for: the status tint behind a
/// semantic card, and the matching text color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// `success` text color (`#16A34A` light, `#22C55E` dark).
    pub success: Color,
    /// `successTint` fill (`#DCFCE7` light, 14% success dark).
    pub success_tint: Color,
    /// `warning` text color (`#F59E0B` light, `#FBBF24` dark).
    pub warning: Color,
    /// `warningTint` fill (`#FEF3C7` light, 14% warning dark).
    pub warning_tint: Color,
    /// `error` text color (`#EF4444` light, `#F87171` dark).
    pub error: Color,
    /// `errorTint` fill (`#FEE2E2` light, 15% error dark).
    pub error_tint: Color,
    /// `primaryTint` fill: the selected mode card, and accent-tinted states.
    pub primary_tint: Color,
}

impl Tokens {
    /// The `tokens.json` light palette.
    pub const fn light() -> Self {
        Self {
            success: Color::hex(0x16A34A),
            success_tint: Color::hex(0xDCFCE7),
            warning: Color::hex(0xF59E0B),
            warning_tint: Color::hex(0xFEF3C7),
            error: Color::hex(0xEF4444),
            error_tint: Color::hex(0xFEE2E2),
            primary_tint: Color::hex(0xEEF2FF),
        }
    }

    /// The `tokens.json` dark palette.
    pub fn dark() -> Self {
        let success = Color::hex(0x22C55E);
        let warning = Color::hex(0xFBBF24);
        let error = Color::hex(0xF87171);
        Self {
            success,
            success_tint: success.alpha(0.14),
            warning,
            warning_tint: warning.alpha(0.14),
            error,
            error_tint: error.alpha(0.15),
            primary_tint: Color::hex(0x1E1B4B),
        }
    }
}

impl Default for Tokens {
    fn default() -> Self {
        Self::light()
    }
}

/// Light theme with the prototype's tokens.
pub fn light_theme() -> Theme {
    let tokens = Tokens::light();
    let mut t = Theme::light();
    t.background = Color::hex(0xF8FAFC); // --bg
    t.foreground = Color::hex(0x0F172A); // --text-primary
    t.surface = Color::hex(0xFFFFFF); // --surface
    t.muted = Color::hex(0xF1F5F9); // --surface-subtle
    t.muted_foreground = Color::hex(0x64748B); // --text-secondary
    t.border = Color::hex(0xE2E8F0); // --border
    t.border_strong = Color::hex(0xCBD5E1);
    t.accent = Color::hex(0x6366F1);
    t.accent_hover = Color::hex(0x4F46E5);
    t.accent_active = Color::hex(0x4338CA);
    t.accent_foreground = Color::hex(0xFFFFFF);
    t.secondary = Color::hex(0xF1F5F9);
    t.secondary_foreground = Color::hex(0x0F172A);
    t.danger = Color::hex(0xEF4444);
    t.danger_hover = Color::hex(0xDC2626);
    t.danger_active = Color::hex(0xB91C1C);
    t.danger_foreground = Color::hex(0xFFFFFF);
    t.success = tokens.success;
    t.success_foreground = Color::hex(0xFFFFFF);
    t.warning = tokens.warning;
    t.warning_foreground = Color::hex(0x0F172A);
    t.ring = Color::hex(0x6366F1).alpha(0.30);
    t.selection = tokens.primary_tint; // --primary-tint
    tune(&mut t);
    t
}

/// Dark theme with the prototype's tokens.
pub fn dark_theme() -> Theme {
    let tokens = Tokens::dark();
    let mut t = Theme::dark();
    t.background = Color::hex(0x0F172A); // --bg
    t.foreground = Color::hex(0xF8FAFC); // --text-primary
    t.surface = Color::hex(0x1E293B); // --surface
    t.muted = Color::hex(0x334155); // --surface-subtle
    t.muted_foreground = Color::hex(0x94A3B8); // --text-secondary
    t.border = Color::hex(0x334155); // --border
    t.border_strong = Color::hex(0x475569);
    t.accent = Color::hex(0x818CF8);
    t.accent_hover = Color::hex(0x6366F1);
    t.accent_active = Color::hex(0x4F46E5);
    t.accent_foreground = Color::hex(0xFFFFFF);
    t.secondary = Color::hex(0x334155);
    t.secondary_foreground = Color::hex(0xF8FAFC);
    t.danger = Color::hex(0xF87171);
    t.danger_hover = Color::hex(0xEF4444);
    t.danger_active = Color::hex(0xDC2626);
    t.danger_foreground = Color::hex(0x0F172A);
    t.success = tokens.success;
    t.success_foreground = Color::hex(0x0F172A);
    t.warning = tokens.warning;
    t.warning_foreground = Color::hex(0x0F172A);
    t.ring = Color::hex(0x818CF8).alpha(0.35);
    t.selection = tokens.primary_tint;
    tune(&mut t);
    t
}

/// Typography, radii and control heights shared by both themes (Tailwind scale).
fn tune(t: &mut Theme) {
    t.font_size = 14.0; // text-sm body
    t.font_size_sm = 12.0; // text-xs notes / labels
    t.font_size_heading = 16.0; // text-base headings
    t.font_size_title = 18.0;
    t.radius_sm = 8.0; // rounded-lg
    t.radius = 10.0; // rounded-[10px] buttons
    t.radius_lg = 12.0; // rounded-xl cards
    t.control_height_sm = 28.0; // h-7 small button
    t.control_height = 36.0;
    t.control_height_lg = 44.0; // h-11 large button
    t.row_height = 36.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_share_accent_family_and_darkness() {
        assert!(!light_theme().is_dark());
        assert!(dark_theme().is_dark());
        // Accent is the prototype indigo in each theme.
        assert_eq!(light_theme().accent, Color::hex(0x6366F1));
        assert_eq!(dark_theme().accent, Color::hex(0x818CF8));
    }

    /// The semantic tints follow the design tokens: dark uses translucent
    /// versions of the tint color, light uses distinct solids.
    #[test]
    fn semantic_tints_follow_design_tokens() {
        let light = Tokens::light();
        assert_eq!(light.success, Color::hex(0x16A34A));
        assert_eq!(light.success_tint, Color::hex(0xDCFCE7));
        assert_eq!(light.warning, Color::hex(0xF59E0B));
        assert_eq!(light.warning_tint, Color::hex(0xFEF3C7));
        assert_eq!(light.error, Color::hex(0xEF4444));
        assert_eq!(light.error_tint, Color::hex(0xFEE2E2));
        assert_eq!(light.primary_tint, Color::hex(0xEEF2FF));

        let dark = Tokens::dark();
        assert_eq!(dark.success, Color::hex(0x22C55E));
        assert_eq!(dark.success_tint, dark.success.alpha(0.14));
        assert_eq!(dark.warning_tint, dark.warning.alpha(0.14));
        assert_eq!(dark.error_tint, dark.error.alpha(0.15));
        assert_eq!(dark.primary_tint, Color::hex(0x1E1B4B));

        // And the theme pages the tints into its CPUI slots.
        assert_eq!(light_theme().success, light.success);
        assert_eq!(dark_theme().warning, dark.warning);
        assert_eq!(light_theme().selection, light.primary_tint);
        assert_eq!(dark_theme().selection, dark.primary_tint);
    }
}
