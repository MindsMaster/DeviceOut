use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Arc;

use nih_plug_egui::egui::{PaintCallback, Painter, Pos2, Rect, Shape};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::WindowFromDC;
use windows_sys::Win32::Graphics::OpenGL::wglGetCurrentDC;
use windows_sys::Win32::UI::Input::Ime::{
    ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, IsIconic, IsWindowVisible, SystemParametersInfoW, GA_ROOT,
    SPI_GETCLIENTAREAANIMATION,
};

use super::keys::{Claim, Keys};

#[derive(Debug, Default)]
pub(super) struct Window {
    handle: Arc<AtomicIsize>,
    claim: Claim,
}

impl Window {
    fn handle(&self) -> Option<HWND> {
        let raw = self.handle.load(Ordering::Relaxed);
        (raw != 0).then_some(raw as HWND)
    }

    /// OpenGL 上下文生效时才查得到句柄
    pub(super) fn look_up(&self, painter: &Painter) {
        if self.handle().is_some() {
            return;
        }
        let slot = Arc::clone(&self.handle);
        let callback = egui_glow::CallbackFn::new(move |_, _| {
            let window = unsafe { WindowFromDC(wglGetCurrentDC()) };
            slot.store(window as isize, Ordering::Relaxed);
        });
        painter.add(Shape::Callback(PaintCallback {
            rect: painter.clip_rect(),
            callback: Arc::new(callback),
        }));
    }

    pub(super) fn hidden(&self) -> bool {
        self.handle().is_some_and(|window| unsafe {
            IsWindowVisible(window) == 0 || IsIconic(GetAncestor(window, GA_ROOT)) != 0
        })
    }

    pub(super) fn claim_keys(&mut self, keys: Keys, clicked: bool) {
        if let Some(window) = self.handle() {
            self.claim.update(window, keys, clicked);
        }
    }

    pub(super) fn left_for_host(&self) -> bool {
        self.handle()
            .is_some_and(|window| self.claim.left_for_host(window))
    }

    /// egui-baseview 不处理输入法位置
    pub(super) fn place_ime(&self, caret: Rect, pixels_per_point: f32) {
        let Some(window) = self.handle() else {
            return;
        };
        let Pos2 { x, y } = caret.left_top() * pixels_per_point;
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT {
                x: x as i32,
                y: y as i32,
            },
            rcArea: Default::default(),
        };
        unsafe {
            let input = ImmGetContext(window);
            if !input.is_null() {
                ImmSetCompositionWindow(input, &form);
                ImmReleaseContext(window, input);
            }
        }
    }
}

pub(super) fn motion_reduced() -> bool {
    let mut animated = 1i32;
    let known = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::from_mut(&mut animated).cast(),
            0,
        )
    };
    known != 0 && animated == 0
}
