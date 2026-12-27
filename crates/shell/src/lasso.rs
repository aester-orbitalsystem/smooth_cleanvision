//! The selection box on a desktop without icons. Its window exists only while the button is held.
use crate::win;
use smooth_compose::parts::Frame;
use smooth_compose::Gfx;
use smooth_core::color::Color;
use smooth_core::rect;
use smooth_platform::desk::Drawn;
use smooth_platform::util::hwnd;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

pub struct Box {
    _target: DesktopWindowTarget,
    window: Window,
    /// The outline and the filling.
    frames: [Frame; 2],
    origin: (i32, i32),
    scale: f32,
}
/// Goes away with its owner, also when the rest could not be made.
struct Window(isize);
impl Drop for Window {
    fn drop(&mut self) {
        win::destroy(self.0);
    }
}

impl Box {
    pub fn new(gfx: &Gfx, accent: Color, scale: f32, desktop: isize) -> Result<Box> {
        let (h, (x, y, w, tall)) = win::sheet(desktop)?;
        let window = Window(h);
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(h), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let size = (w as f32, tall as f32);
        let frames = [Frame::new(gfx, size, scale.round().max(1.0), accent)?, Frame::new(gfx, size, 0.0, accent.alpha(0.22))?];
        for f in &frames {
            root.Children()?.InsertAtBottom(&f.visual)?;
        }
        Ok(Box { window, _target: target, frames, origin: (x, y), scale })
    }
    pub fn show(&self, d: Drawn) -> Result<()> {
        let (x, y, w, h) = d.area;
        let r = rect((x - self.origin.0) as f32, (y - self.origin.1) as f32, w as f32, h as f32);
        for f in &self.frames {
            f.go(r, 3.0 * self.scale, None, Duration::ZERO)?;
        }
        win::visible(self.window.0, true);
        Ok(())
    }
}
