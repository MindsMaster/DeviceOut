use std::ptr::null_mut;
use std::sync::Arc;

use nih_plug_egui::egui;
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetFocus, SetFocus, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetPropW, IsWindow, RemovePropW, SetPropW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, MSG, PM_REMOVE, WH_GETMESSAGE, WM_CHAR,
    WM_DEADCHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_NULL,
};

const CLAIM: PCWSTR = w!("DeviceOut.Keys");
const COMPOSING: PCWSTR = w!("DeviceOut.Composing");
const BUSY: usize = 2;
const IDLE: usize = 1;
const EXTENDED: LPARAM = 1 << 24;
/// 左 Ctrl 的扫描码和松开标志
const CONTROL_RELEASED: LPARAM = 0xC01D_0001;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Keys {
    #[default]
    Host,
    Escape,
    All,
}

impl Keys {
    fn of(window: HWND) -> Self {
        match unsafe { GetPropW(window, CLAIM) } as usize {
            0 => Self::Host,
            1 => Self::Escape,
            _ => Self::All,
        }
    }

    fn cover(self, msg: &MSG) -> bool {
        let key = matches!(msg.message, WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_DEADCHAR);
        key && match self {
            Self::Host => false,
            // 键码与字符码相同
            Self::Escape => msg.wParam == VK_ESCAPE as WPARAM,
            Self::All => true,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Claim {
    keys: Keys,
    before: isize,
}

impl Claim {
    pub(super) fn update(&mut self, window: HWND, keys: Keys, clicked: bool) {
        let had = std::mem::replace(&mut self.keys, keys);
        if keys == had && !clicked {
            return;
        }
        let focus = unsafe { GetFocus() };
        if keys == Keys::Host {
            if had != Keys::Host {
                unsafe { RemovePropW(window, CLAIM) };
                let before = self.before as HWND;
                if focus == window && unsafe { IsWindow(before) } != 0 {
                    unsafe { SetFocus(before) };
                }
            }
            return;
        }
        unsafe { SetPropW(window, CLAIM, keys as usize as _) };
        if focus == window {
            if had == Keys::Host {
                self.before = 0;
            }
        } else if keys > had || clicked {
            self.before = focus as isize;
            unsafe { SetFocus(window) };
        }
    }

    pub(super) fn left_for_host(&self, window: HWND) -> bool {
        let focus = unsafe { GetFocus() };
        self.keys == Keys::All && !focus.is_null() && focus != window
    }
}

/// 点击结束拼字时 输入法会吞掉按下
pub(super) fn note_composing(window: HWND, composing: bool) {
    let held = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0;
    mark_press(window, composing, held);
}

/// 松开的消息在下一帧前必已处理
fn mark_press(window: HWND, composing: bool, held: bool) {
    unsafe {
        let mark = GetPropW(window, COMPOSING) as usize;
        if composing || (held && mark != 0) {
            SetPropW(window, COMPOSING, BUSY as _);
        } else if mark == BUSY {
            SetPropW(window, COMPOSING, IDLE as _);
        } else {
            RemovePropW(window, COMPOSING);
        }
    }
}

unsafe fn restore_press(msg: &MSG) {
    let clicked = matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONUP);
    unsafe {
        if clicked && !RemovePropW(msg.hwnd, COMPOSING).is_null() && msg.message == WM_LBUTTONUP {
            DispatchMessageW(&MSG {
                message: WM_LBUTTONDOWN,
                ..*msg
            });
        }
    }
}

#[derive(Debug)]
struct Hook(isize);

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { UnhookWindowsHookEx(self.0 as _) };
    }
}

/// 宿主在消息循环里先处理按键 只能在那之前截下
pub(super) fn listen(ctx: &egui::Context) {
    let hook = Hook(install());
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, Arc::new(hook)));
}

fn install() -> isize {
    unsafe {
        SetWindowsHookExW(
            WH_GETMESSAGE,
            Some(before_host),
            null_mut(),
            GetCurrentThreadId(),
        ) as isize
    }
}

unsafe extern "system" fn before_host(code: i32, removed: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && removed == PM_REMOVE as WPARAM {
        let msg = unsafe { &mut *(lparam as *mut MSG) };
        unsafe { restore_press(msg) };
        if Keys::of(msg.hwnd).cover(msg) {
            let taken = *msg;
            msg.message = WM_NULL;
            unsafe { deliver(&taken) };
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, removed, lparam) }
}

unsafe fn deliver(msg: &MSG) {
    unsafe {
        // AltGr 会带出一个假的左 Ctrl
        let alt_gr = msg.message == WM_KEYDOWN
            && msg.wParam == VK_MENU as WPARAM
            && msg.lParam & EXTENDED != 0;
        if alt_gr {
            DispatchMessageW(&MSG {
                message: WM_KEYUP,
                wParam: VK_CONTROL as WPARAM,
                lParam: CONTROL_RELEASED,
                ..*msg
            });
        }
        TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_SPACE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, PeekMessageW, PostMessageW, RegisterClassW,
        SendMessageW, WM_IME_CHAR, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    use super::*;

    const A: u16 = b'A' as u16;

    type Keystrokes = Vec<(u32, u16)>;

    thread_local! {
        static SEEN: RefCell<Keystrokes> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "system" fn editor_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if matches!(
            message,
            WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONUP
        ) {
            SEEN.with_borrow_mut(|seen| seen.push((message, wparam as u16)));
            return 0;
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    struct Stage {
        editor: HWND,
        host: HWND,
        _hook: Hook,
    }

    impl Stage {
        fn new() -> Self {
            let class = w!("DeviceOut.KeysTest");
            let window = |title| unsafe {
                CreateWindowExW(
                    0,
                    class,
                    title,
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    0,
                    0,
                    200,
                    100,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            unsafe {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(editor_proc),
                    lpszClassName: class,
                    ..std::mem::zeroed()
                });
            }
            Self {
                editor: window(w!("editor")),
                host: window(w!("host")),
                _hook: Hook(install()),
            }
        }

        fn press(&self, key: u16) {
            unsafe {
                PostMessageW(self.editor, WM_KEYDOWN, key as WPARAM, 1);
                PostMessageW(self.editor, WM_KEYUP, key as WPARAM, 0xC000_0001);
            }
        }

        fn click(&self, messages: &[u32]) -> Vec<u32> {
            for message in messages {
                unsafe { PostMessageW(self.editor, *message, 0, 0) };
            }
            let (seen, _) = self.run_host();
            seen.iter().map(|(message, _)| *message).collect()
        }

        /// 宿主把取到的按键都当快捷键 不再分发
        fn run_host(&self) -> (Keystrokes, Keystrokes) {
            SEEN.take();
            let mut shortcuts = Vec::new();
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if matches!(msg.message, WM_KEYDOWN | WM_KEYUP | WM_CHAR) {
                    shortcuts.push((msg.message, msg.wParam as u16));
                    continue;
                }
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            (SEEN.take(), shortcuts)
        }
    }

    impl Drop for Stage {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.editor);
                DestroyWindow(self.host);
            }
        }
    }

    #[test]
    fn typing_reaches_the_editor_and_never_the_host() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        claim.update(stage.editor, Keys::All, false);
        stage.press(A);
        stage.press(VK_SPACE);
        stage.press(VK_BACK);
        let (typed, shortcuts) = stage.run_host();
        assert_eq!(shortcuts, []);
        let chars: Vec<u16> = typed
            .iter()
            .filter(|(message, _)| *message == WM_CHAR)
            .map(|(_, c)| *c)
            .collect();
        assert_eq!(chars, [u16::from(b'a'), VK_SPACE, VK_BACK]);
        assert_eq!(typed.len(), 9, "{typed:?}");
    }

    #[test]
    fn text_from_an_input_method_reaches_the_editor() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        claim.update(stage.editor, Keys::All, false);
        let committed = ['中' as u16, '文' as u16];
        for unit in committed {
            unsafe { SendMessageW(stage.editor, WM_IME_CHAR, unit as WPARAM, 1) };
        }
        let (typed, shortcuts) = stage.run_host();
        assert_eq!(shortcuts, []);
        assert_eq!(typed, committed.map(|unit| (WM_CHAR, unit)));
    }

    #[test]
    fn keys_stay_with_the_host_while_nothing_is_edited() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        stage.press(VK_SPACE);
        let (typed, shortcuts) = stage.run_host();
        assert_eq!(typed, []);
        assert_eq!(shortcuts, [(WM_KEYDOWN, VK_SPACE), (WM_KEYUP, VK_SPACE)]);

        claim.update(stage.editor, Keys::All, false);
        claim.update(stage.editor, Keys::Host, false);
        stage.press(VK_SPACE);
        assert_eq!(stage.run_host().0, []);
    }

    #[test]
    fn an_open_menu_only_takes_escape() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        claim.update(stage.editor, Keys::Escape, false);
        stage.press(VK_SPACE);
        stage.press(VK_ESCAPE);
        let (typed, shortcuts) = stage.run_host();
        assert_eq!(shortcuts, [(WM_KEYDOWN, VK_SPACE), (WM_KEYUP, VK_SPACE)]);
        assert!(typed.contains(&(WM_CHAR, VK_ESCAPE)), "{typed:?}");
        assert!(typed.iter().all(|(_, key)| *key == VK_ESCAPE), "{typed:?}");
    }

    const CLICK: [u32; 2] = [WM_LBUTTONDOWN, WM_LBUTTONUP];

    #[test]
    fn a_press_swallowed_by_the_input_method_is_put_back() {
        let stage = Stage::new();
        note_composing(stage.editor, true);
        assert_eq!(stage.click(&[WM_LBUTTONUP]), CLICK);
        assert_eq!(stage.click(&[WM_LBUTTONUP]), [WM_LBUTTONUP]);
    }

    #[test]
    fn a_release_during_a_frame_still_gets_its_press_back() {
        let stage = Stage::new();
        note_composing(stage.editor, true);
        note_composing(stage.editor, false);
        assert_eq!(stage.click(&[WM_LBUTTONUP]), CLICK);
    }

    #[test]
    fn a_long_press_that_was_swallowed_is_put_back_too() {
        let stage = Stage::new();
        mark_press(stage.editor, true, false);
        for held in [true, true, true, true, false] {
            mark_press(stage.editor, false, held);
        }
        assert_eq!(stage.click(&[WM_LBUTTONUP]), CLICK);
    }

    #[test]
    fn a_click_after_composing_presses_only_once() {
        let stage = Stage::new();
        for frames in 0..4 {
            note_composing(stage.editor, true);
            for _ in 0..frames {
                note_composing(stage.editor, false);
            }
            assert_eq!(stage.click(&CLICK), CLICK, "{frames}");
            assert_eq!(stage.click(&[WM_LBUTTONUP]), [WM_LBUTTONUP], "{frames}");
        }
        note_composing(stage.editor, true);
        note_composing(stage.editor, false);
        note_composing(stage.editor, false);
        assert_eq!(stage.click(&[WM_LBUTTONUP]), [WM_LBUTTONUP]);
    }

    #[test]
    fn alt_gr_does_not_leave_ctrl_held_in_the_editor() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        claim.update(stage.editor, Keys::All, false);
        unsafe {
            PostMessageW(stage.editor, WM_KEYDOWN, VK_CONTROL as WPARAM, 0x1D_0001);
            PostMessageW(stage.editor, WM_KEYDOWN, VK_MENU as WPARAM, 0x138_0001);
        }
        let (typed, _) = stage.run_host();
        assert_eq!(
            typed,
            [
                (WM_KEYDOWN, VK_CONTROL),
                (WM_KEYUP, VK_CONTROL),
                (WM_KEYDOWN, VK_MENU)
            ]
        );
    }

    #[test]
    fn the_host_gets_its_focus_back() {
        let stage = Stage::new();
        let mut claim = Claim::default();
        unsafe { SetFocus(stage.host) };
        claim.update(stage.editor, Keys::All, false);
        assert_eq!(unsafe { GetFocus() }, stage.editor);
        assert!(!claim.left_for_host(stage.editor));
        claim.update(stage.editor, Keys::Host, false);
        assert_eq!(unsafe { GetFocus() }, stage.host);

        claim.update(stage.editor, Keys::All, false);
        unsafe { SetFocus(stage.host) };
        assert!(claim.left_for_host(stage.editor));
        claim.update(stage.editor, Keys::Escape, false);
        assert_eq!(unsafe { GetFocus() }, stage.host);
    }
}
