//! `GameWidget` — a custom iced widget that renders the SNES framebuffer.
//!
//! # Why a custom widget instead of `Image`?
//!
//! `iced::widget::Image` with `Handle::from_rgba` works fine and is simpler,
//! but a custom widget gives us:
//!   - Pixel-perfect integer scaling (no sub-pixel filtering artifacts)
//!   - Direct control over aspect ratio enforcement (8:7 PAR for SNES)
//!   - A hook for future CRT shader integration
//!   - Keyboard/gamepad focus handling without a wrapper `MouseArea`
//!
//! If you don't need those things yet, replace this widget with:
//!
//!   ```rust
//!   Image::new(Handle::from_rgba(256, 224, framebuffer.to_vec()))
//!       .filter_method(FilterMethod::Nearest)
//!       .content_fit(ContentFit::Contain)
//!   ```
//!
//! # How it works
//!
//! `draw()` converts the raw framebuffer bytes into an `image::Handle` and
//! asks the renderer to draw it scaled to fill the widget's layout bounds,
//! maintaining the SNES's aspect ratio with black bars if needed.

use iced::{
    Element, Length, Rectangle, Size,
    advanced::{
        Layout, Widget,
        layout::{Limits, Node},
        renderer,
        widget::Tree,
    },
    mouse,
};
use iced::widget::image::{self, FilterMethod};
use iced::advanced::Renderer as AdvRenderer;
use iced::advanced::image::Renderer as ImageRenderer;
use crate::framebuffer::SharedFramebuffer;

// SNES native resolution
const SNES_WIDTH: u32 = 256;
const SNES_HEIGHT: u32 = 224;
// SNES pixel aspect ratio: pixels are slightly taller than wide
// Real PAR is 8:7; approximated here as a float multiplier.
const SNES_PAR: f32 = 8.0 / 7.0;

pub struct EmuState {
    framebuffer: SharedFramebuffer,
    title: String,
    paused: bool,
}

/// A widget that displays a 256×224 SNES framebuffer with correct aspect ratio.
pub struct GameWidget<'a> {
    /// Raw RGBA8888 framebuffer bytes (256 × 224 × 4 = 229376 bytes).
    framebuffer: &'a [u8],
    /// Integer scale factor (1 = native, 2 = 2×, etc.). 0 = fit to container.
    scale: u32,
    /// Whether to apply nearest-neighbour filtering (sharp pixels).
    nearest: bool,
}

impl<'a> GameWidget<'a> {
    pub fn new(framebuffer: &'a [u8]) -> Self {
        Self {
            framebuffer,
            scale: 0,      // fit by default
            nearest: true,   // sharp pixels by default
        }
    }

    /// Force a specific integer scale (1×, 2×, 3×, …).
    pub fn scale(mut self, s: u32) -> Self {
        self.scale = s;
        self
    }

    /// Use bilinear filtering instead of nearest-neighbour.
    pub fn smooth(mut self) -> Self {
        self.nearest = false;
        self
    }

    // Convert raw bytes into an iced image handle.
    fn make_handle(&self) -> image::Handle {
        image::Handle::from_rgba(
            SNES_WIDTH,
            SNES_HEIGHT,
            self.framebuffer.to_vec(),
        )
    }

    /// Compute the output size in logical pixels for a given container size,
    /// honouring the SNES pixel aspect ratio and integer scale preference.
    fn output_size(&self, available: Size) -> Size {
        // Displayed aspect ratio: width × PAR : height
        let display_w = SNES_WIDTH as f32 * SNES_PAR;
        let display_h = SNES_HEIGHT as f32;

        if self.scale > 0 {
            // Fixed integer scale — ignore container size
            Size::new(
                display_w * self.scale as f32,
                display_h * self.scale as f32,
            )
        } else {
            // Fit inside available space, maintaining aspect ratio
            let scale_x = available.width / display_w;
            let scale_y = available.height / display_h;
            let scale = scale_x.min(scale_y).floor().max(1.0);
            Size::new(display_w * scale, display_h * scale)
        }
    }
}

// -----------------------------------------------------------------------------
// Widget implementation
// -----------------------------------------------------------------------------

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer>
for GameWidget<'a>
where
    Renderer: AdvRenderer + ImageRenderer<Handle=image::Handle>,
{
    fn size(&self) -> Size<Length> {
        // Tell iced we want to fill whatever space is given to us
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &Limits) -> Node {
        let available = limits.max();
        let size = self.output_size(available);
        Node::new(size)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();

        // Centre the game image within the widget bounds (for black bars)
        let img_size = self.output_size(bounds.size());

        let x_offset = (bounds.width - img_size.width) / 2.0;
        let y_offset = (bounds.height - img_size.height) / 2.0;

        let img_bounds = Rectangle {
            x: bounds.x + x_offset,
            y: bounds.y + y_offset,
            width: img_size.width,
            height: img_size.height,
        };

        let handle = self.make_handle();
        let image = iced::advanced::image::Image {
            handle,
            filter_method: if self.nearest {
                FilterMethod::Nearest
            } else {
                FilterMethod::Linear
            },
            rotation: iced::Radians(0.0),
            border_radius: Default::default(),
            opacity: 1.0,
            snap: true,
        };
        renderer.draw_image(
            image,
            img_bounds,
            img_bounds
        );
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &iced::Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) -> () {
        // Events are handled at the App level via Subscription.
        // Return Ignored so other widgets (e.g. toolbar buttons) still fire.
        let _ = (event, shell);
    }
}

// -----------------------------------------------------------------------------
// Into Element
// -----------------------------------------------------------------------------

impl<'a, Message, Theme, Renderer> From<GameWidget<'a>>
for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: AdvRenderer
    + ImageRenderer<Handle=image::Handle>
    + 'a,
{
    fn from(widget: GameWidget<'a>) -> Self {
        Element::new(widget)
    }
}
