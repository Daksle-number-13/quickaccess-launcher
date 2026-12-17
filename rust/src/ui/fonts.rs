//! The UI text font: Malgun Gothic by default, or the embedded Mabinogi
//! Classic font (마비옛체).
//!
//! The font file is embedded unmodified, as its licence requires. DirectWrite
//! reads it through an in-memory font collection and GDI (the edit boxes)
//! through a process-private font resource; neither installs it for the
//! system or other apps.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use windows::Win32::Graphics::Gdi::AddFontMemResourceEx;

use crate::log_warn;
use crate::model::UiFont;

/// Nexon's Mabinogi Classic TTF, byte-for-byte as distributed.
pub const MABINOGI_TTF: &[u8] = include_bytes!("../../../assets/Mabinogi_Classic_TTF.ttf");
/// The family name inside the font's `name` table.
pub const MABINOGI_FAMILY: &str = "Mabinogi_Classic";
pub const DEFAULT_FAMILY: &str = "Malgun Gothic";

static MABINOGI: AtomicBool = AtomicBool::new(false);

/// Select the font for every window drawn after this call.
pub fn set_choice(font: UiFont) {
    MABINOGI.store(font == UiFont::Mabinogi, Ordering::Relaxed);
}

pub fn choice() -> UiFont {
    if MABINOGI.load(Ordering::Relaxed) {
        UiFont::Mabinogi
    } else {
        UiFont::Malgun
    }
}

/// Register the embedded font for this process's GDI text once. Returns
/// whether GDI can use it.
pub fn ensure_gdi_font() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let mut installed = 0_u32;
        // SAFETY: GDI copies the font bytes; the count is a valid out-param.
        let handle = unsafe {
            AddFontMemResourceEx(
                MABINOGI_TTF.as_ptr() as *const core::ffi::c_void,
                MABINOGI_TTF.len() as u32,
                None,
                &mut installed,
            )
        };
        let ok = !handle.is_invalid() && installed > 0;
        if !ok {
            log_warn!("Unable to load the Mabinogi Classic font for edit boxes");
        }
        ok
    })
}

/// The GDI family to use for edit boxes with the current choice.
pub fn gdi_family() -> &'static str {
    if choice() == UiFont::Mabinogi && ensure_gdi_font() {
        MABINOGI_FAMILY
    } else {
        DEFAULT_FAMILY
    }
}
