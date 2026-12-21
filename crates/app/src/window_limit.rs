//! The window is never larger than the GPU can draw (2026-12-21).
//!
//! egui-wgpu 0.35 configures the window's surface at the window's size as it is, never checked against the device's
//! `max_texture_dimension_2d` (8192 by default), and wgpu answers a larger one with a validation error that panics.
//! Another program resizing the window could kill the app that way: a scripted
//! `SetWindowPos(…, 1934, <a window handle by mistake>)` made the window 1934×65535 (Windows' own ceiling) and the
//! surface (1918, 65496) — `Surface::configure` panicked. A window stretched across three 4K monitors (11,520 px), as
//! PowerToys FancyZones spans zones, would do the same.
//!
//! ⚠ A maximum inner size (`ViewportCommand::MaxInnerSize`) does NOT stop this on Windows: winit 0.30 answers
//! `WM_WINDOWPOSCHANGING` itself and never passes it to `DefWindowProc`, which is where Windows applies
//! `WM_GETMINMAXINFO`'s limits to a `SetWindowPos`. Measured with a probe on winit 0.30.13: a 900×700 maximum, then an
//! outside `SetWindowPos(1934×1087)`, left a 1918×1048 window. So on Windows the window is subclassed and the size
//! capped in that message, after winit's own handling — the last word on it. A no-op elsewhere, like `console`.

/// The outer size a window asked for `cx × cy` (physical pixels, `SetWindowPos`'s `WINDOWPOS`) with `flags` may take,
/// when that differs: each side at most `max_side`. `None` when the request may stand, or does not size the window
/// (`SWP_NOSIZE`). ⚠ It caps the OUTER size, so the client area — the surface — stays a frame's width under the limit;
/// nobody misses those few pixels, and no frame has to be measured.
pub fn capped(flags: u32, cx: i32, cy: i32, max_side: usize) -> Option<(i32, i32)> {
    const SWP_NOSIZE: u32 = 0x0001;
    let max = i32::try_from(max_side).unwrap_or(i32::MAX);
    (flags & SWP_NOSIZE == 0 && (cx > max || cy > max)).then(|| (cx.min(max), cy.min(max)))
}

/// Keeps the window `window` (its Win32 handle) at most `max_side` pixels a side, whoever sizes it. On the thread that
/// created the window. Nothing elsewhere, or without a handle.
pub fn install(window: Option<isize>, max_side: usize) {
    #[cfg(windows)]
    {
        if let Some(hwnd) = window {
            windows::install(hwnd, max_side);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, max_side);
}

#[cfg(windows)]
mod windows {
    //! The subclass. ⚠ Declared by hand, like `console.rs` and `display_detect.rs`; the three `comctl32` calls are
    //! exported by name by the system's 5.82 copy too, which is the one the app loads (it has no Common Controls 6
    //! manifest).

    /// A subclass procedure, `SUBCLASSPROC`.
    pub(super) type SubclassProc =
        unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "comctl32")]
    extern "system" {
        pub(super) fn SetWindowSubclass(
            hwnd: isize,
            proc: SubclassProc,
            id: usize,
            data: usize,
        ) -> i32;
        pub(super) fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize)
            -> isize;
        fn RemoveWindowSubclass(hwnd: isize, proc: SubclassProc, id: usize) -> i32;
    }

    /// `WINDOWPOS`.
    #[repr(C)]
    struct WindowPos {
        hwnd: isize,
        insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    }

    const WM_WINDOWPOSCHANGING: u32 = 0x0046;
    const WM_NCDESTROY: u32 = 0x0082;
    /// This subclass's id on the window — any constant, unique among the window's subclasses.
    const ID: usize = 0x5253_5752; // "RSWR"

    pub(super) fn install(hwnd: isize, max_side: usize) {
        // SAFETY: `hwnd` is the window eframe just created on this thread; the procedure and its data (a number) live
        // as long as the program.
        if unsafe { SetWindowSubclass(hwnd, cap_size, ID, max_side) } == 0 {
            eprintln!("window size limit not installed: the window may be sized past what the GPU can draw");
        }
    }

    /// Every message to the window passes through here; only `WM_WINDOWPOSCHANGING` is touched.
    unsafe extern "system" fn cap_size(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
        id: usize,
        max_side: usize,
    ) -> isize {
        // SAFETY (whole body): the system calls this with the message's own arguments; `WM_WINDOWPOSCHANGING`'s
        // `lparam` is the `WINDOWPOS` it will apply once this returns.
        unsafe {
            match msg {
                WM_WINDOWPOSCHANGING => {
                    // winit's handling first — it may move a fullscreen window onto another monitor — then the cap.
                    let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                    if let Some(pos) = (lparam as *mut WindowPos).as_mut() {
                        if let Some((cx, cy)) = super::capped(pos.flags, pos.cx, pos.cy, max_side) {
                            pos.cx = cx;
                            pos.cy = cy;
                        }
                    }
                    result
                }
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, cap_size, id);
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                }
                _ => DefSubclassProc(hwnd, msg, wparam, lparam),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER_NOACTIVATE: u32 = 0x0014;

    #[test]
    fn a_size_within_the_limit_stands() {
        assert_eq!(capped(SWP_NOZORDER_NOACTIVATE, 1934, 1087, 8192), None);
        assert_eq!(capped(0, 8192, 8192, 8192), None);
    }

    #[test]
    fn each_side_past_the_limit_is_capped_alone() {
        // The crash's own request: Windows had already made the height 65535.
        assert_eq!(
            capped(SWP_NOZORDER_NOACTIVATE, 1934, 65535, 8192),
            Some((1934, 8192))
        );
        assert_eq!(capped(0, 11_520, 2160, 8192), Some((8192, 2160)));
        assert_eq!(capped(0, 65535, 65535, 16384), Some((16384, 16384)));
    }

    #[test]
    fn a_request_that_does_not_size_the_window_is_left_alone() {
        assert_eq!(capped(SWP_NOSIZE, 65535, 65535, 8192), None);
    }

    #[test]
    fn a_limit_past_what_a_window_size_can_hold_caps_nothing() {
        assert_eq!(capped(0, i32::MAX, 1, usize::MAX), None);
    }

    /// The real wiring, on a real (never shown) window whose own procedure swallows `WM_WINDOWPOSCHANGING` the way
    /// winit's does — so Windows' own limits are out of the way, and only the cap can stop the size.
    #[cfg(windows)]
    #[test]
    fn the_subclass_caps_a_resize_from_outside() {
        use super::windows::{DefSubclassProc, SetWindowSubclass};

        #[repr(C)]
        #[derive(Default)]
        struct Rect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn CreateWindowExW(
                ex_style: u32,
                class: *const u16,
                title: *const u16,
                style: u32,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                parent: isize,
                menu: isize,
                instance: isize,
                param: *const std::ffi::c_void,
            ) -> isize;
            fn DestroyWindow(hwnd: isize) -> i32;
            fn SetWindowPos(
                hwnd: isize,
                after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                flags: u32,
            ) -> i32;
            fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        }
        /// winit's shape: `WM_WINDOWPOSCHANGING` answered without `DefWindowProc`.
        unsafe extern "system" fn like_winit(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
            _id: usize,
            _data: usize,
        ) -> isize {
            const WM_WINDOWPOSCHANGING: u32 = 0x0046;
            match msg {
                WM_WINDOWPOSCHANGING => 0,
                // SAFETY: the message's own arguments, passed on.
                _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
            }
        }
        const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a window of a system class, created, sized and destroyed on this thread; every pointer outlives
        // its call.
        let size = |hwnd: isize| {
            let mut r = Rect::default();
            assert_ne!(unsafe { GetWindowRect(hwnd, &mut r) }, 0);
            (r.right - r.left, r.bottom - r.top)
        };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                400,
                300,
                0,
                0,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(hwnd, 0, "no test window");
        assert_ne!(unsafe { SetWindowSubclass(hwnd, like_winit, 1, 0) }, 0);
        let resize = || unsafe { SetWindowPos(hwnd, 0, 0, 0, 3000, 2000, SWP_NOZORDER_NOACTIVATE) };

        // ⚠ The control: without the cap the request goes through whole — past any screen here, so neither the
        // system nor the class stopped it, and the check below can fail.
        assert_ne!(resize(), 0);
        assert_eq!(size(hwnd), (3000, 2000));

        install(Some(hwnd), 1000);
        assert_ne!(resize(), 0);
        assert_eq!(size(hwnd), (1000, 1000));

        // ⚠ Destroying it runs the subclass's own removal (`WM_NCDESTROY`).
        assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);
    }
}
