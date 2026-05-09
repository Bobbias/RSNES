use std::sync::{Arc, Mutex};

pub const FB_WIDTH: usize = 256;
pub const FB_HEIGHT: usize = 224;
pub const FB_PIXELS: usize = FB_WIDTH * FB_HEIGHT;

/// The shared framebuffer. Wrapped in Arc<Mutex<>> so both the emulator
/// and the GUI can hold a reference across thread boundaries.
pub struct Framebuffer {
    pub pixels: Box<[u32; FB_PIXELS]>,  // RGBA8888
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            pixels: Box::new([0xFF_00_00_FF; FB_PIXELS]), // opaque black
        }
    }

    /// View as a flat RGBA byte slice for iced's image::Handle::from_rgba.
    /// Zero-copy: reinterprets the u32 array as bytes.
    pub fn as_rgba_bytes(&self) -> &[u8] {
        // SAFETY: u32 and [u8; 4] have the same layout; all bit patterns valid.
        unsafe {
            std::slice::from_raw_parts(
                self.pixels.as_ptr() as *const u8,
                FB_PIXELS * 4,
            )
        }
    }
}

pub type SharedFramebuffer = Arc<Mutex<Framebuffer>>;