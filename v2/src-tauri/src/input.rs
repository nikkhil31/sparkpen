//! Synthetic copy/paste and window focus, per platform.
//!
//! This module exists because of one bug that cost the whole phase-0 spike:
//!
//! The hotkey handler runs while the user is STILL PHYSICALLY HOLDING the hotkey's
//! modifiers. A synthetic Ctrl+C then arrives as Super+Shift+Ctrl+C and copies nothing.
//! `enigo` cannot fix this — it releases keys it never pressed, which X11 ignores, because
//! the *physical* key state is what matters. On Linux the answer is `xdotool keyup` plus
//! `key --clearmodifiers`, which is precisely what v1 used and proved.
//!
//! Every function here is a no-op-safe wrapper: failures are reported, never panicked, so
//! a missing tool degrades to "could not paste" rather than killing the app.

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::Command;
use std::time::Duration;

/// How long to wait for the user to lift the hotkey before forcing modifiers up.
const MODIFIER_SETTLE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combo {
    Copy,
    Paste,
}

// ================================================================ Linux (X11)

#[cfg(target_os = "linux")]
mod imp {
    use super::*;

    fn key_name(c: Combo) -> &'static str {
        match c {
            Combo::Copy => "ctrl+c",
            Combo::Paste => "ctrl+v",
        }
    }

    /// Force every modifier up. The user's fingers are still on the hotkey; without this the
    /// synthetic keystroke inherits Super and Shift and does nothing useful.
    pub fn release_modifiers() {
        std::thread::sleep(MODIFIER_SETTLE);
        let _ = Command::new("xdotool").args(["keyup", "super", "shift", "ctrl", "alt"]).status();
        std::thread::sleep(Duration::from_millis(80));
    }

    pub fn send(c: Combo) -> Result<(), String> {
        release_modifiers();
        let st = Command::new("xdotool")
            .args(["key", "--clearmodifiers", key_name(c)])
            .status()
            .map_err(|e| format!("xdotool is required on Linux but could not run: {e}"))?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("xdotool key {} failed", key_name(c)))
        }
    }

    pub fn active_window() -> Option<String> {
        let out = Command::new("xdotool").arg("getactivewindow").output().ok()?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!id.is_empty()).then_some(id)
    }

    /// Re-focus a window, bounded.
    ///
    /// `windowactivate --sync` blocks FOREVER when the window manager will not oblige — a
    /// closed window, another workspace, a window refusing focus. v1 hit this and hung. The
    /// `timeout` is not optional.
    pub fn focus_window(id: &str) -> Result<(), String> {
        let st = Command::new("timeout")
            .args(["2", "xdotool", "windowactivate", "--sync", id])
            .status()
            .map_err(|e| format!("could not run xdotool: {e}"))?;
        if st.success() {
            std::thread::sleep(Duration::from_millis(120));
            Ok(())
        } else {
            Err("target window would not activate".into())
        }
    }

    pub fn dependencies_ok() -> Result<(), String> {
        if let Some(problem) = super::session_problem(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        ) {
            return Err(problem);
        }
        // `output()`, not `status()` — status() lets the child inherit our stdout, which
        // printed a stray "/usr/bin/xdotool" line into the app's own log.
        let found = Command::new("sh")
            .arg("-c")
            .arg("command -v xdotool")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if found {
            Ok(())
        } else {
            Err("xdotool is not installed (sudo apt install xdotool)".into())
        }
    }
}

// ================================================================ macOS

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};

    /// enigo shows the system "wants to control this computer" dialog whenever it is created
    /// without permission, unless told not to. Only a deliberate user action should cause that:
    /// a background check (startup, the status poll, releasing modifiers) must stay silent, or
    /// the dialog appears over the welcome screen before it has explained anything.
    fn quiet() -> Settings {
        Settings { open_prompt_to_get_permissions: false, ..Settings::default() }
    }

    /// Ask macOS for Accessibility now, on the user's say-so (the "Open System Settings"
    /// button). This is what adds Sparkpen to the list in Privacy & Security, and it shows the
    /// system dialog once. A no-op when permission is already granted.
    pub fn request_accessibility() {
        let _ = Enigo::new(&Settings::default());
    }

    /// On macOS the modifier problem is the same, but there is no xdotool. enigo's release
    /// does work here because the Quartz event source accepts an explicit flags-cleared
    /// event, unlike X11's physical keymap.
    pub fn release_modifiers() {
        std::thread::sleep(MODIFIER_SETTLE);
        if let Ok(mut e) = Enigo::new(&quiet()) {
            for m in [Key::Meta, Key::Shift, Key::Control, Key::Alt] {
                let _ = e.key(m, Direction::Release);
            }
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    pub fn send(c: Combo) -> Result<(), String> {
        release_modifiers();
        // Raw ANSI virtual keycodes, not Key::Unicode: enigo resolves a Unicode char through
        // the text-input-source API, which macOS 26 asserts must run on the MAIN thread. The
        // hotkey handler runs on a worker thread, so that lookup crashed the whole app
        // (EXC_BREAKPOINT in TSMGetInputSourceProperty). 8 = C, 9 = V.
        let code: u32 = match c {
            Combo::Copy => 8,
            Combo::Paste => 9,
        };
        let mut e = Enigo::new(&Settings::default())
            .map_err(|err| format!("input unavailable — grant Accessibility permission: {err}"))?;
        // Cmd, not Ctrl.
        e.key(Key::Meta, Direction::Press)
            .and_then(|_| e.key(Key::Other(code), Direction::Click))
            .and_then(|_| e.key(Key::Meta, Direction::Release))
            .map_err(|err| format!("input failed: {err}"))
    }

    /// The frontmost application's bundle id, used the way the X11 window id is used.
    ///
    /// Asks LaunchServices (`lsappinfo`), not System Events: System Events kept reporting the
    /// user's app as frontmost after our own (Accessory) app had become active, so the flow
    /// never noticed it had lost the target and never refocused it before the guard.
    pub fn active_window() -> Option<String> {
        let front = Command::new("lsappinfo").arg("front").output().ok()?;
        let asn = String::from_utf8_lossy(&front.stdout).trim().to_string();
        if asn.is_empty() {
            return None;
        }
        let out = Command::new("lsappinfo").args(["info", "-only", "bundleid", &asn]).output().ok()?;
        parse_bundle_id(&String::from_utf8_lossy(&out.stdout))
    }

    /// `"CFBundleIdentifier"="com.apple.TextEdit"` → `com.apple.TextEdit`. An unbundled process
    /// (our own dev build) prints nothing or `[ NULL ]`.
    pub(crate) fn parse_bundle_id(s: &str) -> Option<String> {
        let (_, v) = s.trim().split_once('=')?;
        let id = v.trim().trim_matches('"').to_string();
        (!id.is_empty() && id != "[ NULL ]").then_some(id)
    }

    /// A bundle id is dotted ASCII (`com.apple.TextEdit`). Anything else must never reach AppleScript.
    pub(crate) fn is_safe_bundle_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 255
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
    }

    pub fn focus_window(id: &str) -> Result<(), String> {
        if !is_safe_bundle_id(id) {
            return Err("refusing to focus an application with an unusual bundle id".into());
        }
        let script = format!("tell application id \"{id}\" to activate");
        let st = Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| format!("could not run osascript: {e}"))?;
        if st.success() {
            std::thread::sleep(Duration::from_millis(150));
            Ok(())
        } else {
            Err("target application would not activate".into())
        }
    }

    /// Accessibility permission is the macOS equivalent of a missing dependency: without it
    /// synthetic input silently does nothing, which looks exactly like a broken app.
    pub fn dependencies_ok() -> Result<(), String> {
        match Enigo::new(&quiet()) {
            Ok(_) => Ok(()),
            Err(_) => Err("grant Accessibility permission in System Settings → Privacy & Security".into()),
        }
    }

    #[cfg(test)]
    mod prompt_tests {
        /// A background check must never pop the system dialog (see `quiet`).
        #[test]
        fn background_checks_never_prompt() {
            assert!(!super::quiet().open_prompt_to_get_permissions);
        }
    }
}

// ================================================================ Windows

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::mem::size_of;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, HWND};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
        QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
        VK_RWIN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow,
        SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    /// Virtual-key codes for the letters, not characters: a layout-dependent lookup is what
    /// crashed the macOS build (see the macOS notes above), and Ctrl+C is Ctrl+C on every layout.
    const VK_C: u16 = 0x43;
    const VK_V: u16 = 0x56;

    /// How long to wait for the user to let go of the hotkey before forcing the modifiers up.
    /// Forcing them up straight away is not safe on Windows: the key the user is still holding
    /// (the G of the hotkey) auto-repeats, and with no modifier down that would type "g".
    const RELEASE_WAIT: Duration = Duration::from_millis(1500);
    /// Each side separately: an injected key-up for the generic VK_CONTROL/VK_SHIFT/VK_MENU only
    /// releases the left key, so a right Ctrl, right Shift or AltGr would stay down.
    const MODIFIER_KEYS: [u16; 8] =
        [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

    fn key_event(vk: u16, up: bool) -> INPUT {
        // The right-hand Ctrl, Alt and Win keys are "extended" keys; without the flag the
        // system would treat the event as the left one.
        let extended = if matches!(vk, VK_RCONTROL | VK_RMENU | VK_RWIN) { KEYEVENTF_EXTENDEDKEY } else { 0 };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: extended | if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_events(events: &[INPUT]) -> Result<(), String> {
        // SAFETY: `events` is a valid slice of fully initialised INPUT structs and the size
        // argument is the size of one of them, which is what SendInput requires.
        let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), size_of::<INPUT>() as i32) };
        if sent as usize == events.len() {
            Ok(())
        } else {
            Err(format!(
                "Windows accepted {sent} of {} key events. The app you are typing in may be running as administrator.",
                events.len()
            ))
        }
    }

    fn is_down(vk: u16) -> bool {
        // SAFETY: a plain query. The high bit is set while the key is physically down.
        (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
    }

    /// Wait (bounded) for the hotkey's modifiers to come up on their own, then release any that
    /// are still down so the synthetic Ctrl+C is not seen as Ctrl+Shift+Alt+C.
    pub fn release_modifiers() {
        std::thread::sleep(MODIFIER_SETTLE);
        let start = Instant::now();
        while MODIFIER_KEYS.iter().any(|&k| is_down(k)) && start.elapsed() < RELEASE_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }
        let stuck: Vec<INPUT> = MODIFIER_KEYS.iter().filter(|&&k| is_down(k)).map(|&k| key_event(k, true)).collect();
        if !stuck.is_empty() {
            let _ = send_events(&stuck);
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    /// Whether the process behind `token_of` runs elevated. `None` when it cannot be told.
    fn process_elevated(pid: Option<u32>) -> Option<bool> {
        // SAFETY: every handle opened here is closed before returning, and the out-parameters
        // are correctly sized locals.
        unsafe {
            let process = match pid {
                Some(pid) => {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if h.is_null() {
                        return (GetLastError() == ERROR_ACCESS_DENIED).then_some(true);
                    }
                    h
                }
                None => GetCurrentProcess(),
            };
            let mut token = std::ptr::null_mut();
            let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
            // Opening the token of an elevated process from a normal one is denied.
            let denied = opened == 0 && GetLastError() == ERROR_ACCESS_DENIED;
            if pid.is_some() {
                CloseHandle(process);
            }
            if opened == 0 {
                return denied.then_some(true);
            }
            let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut info as *mut TOKEN_ELEVATION as *mut _,
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            );
            CloseHandle(token);
            (ok != 0).then_some(info.TokenIsElevated != 0)
        }
    }

    /// Windows (UIPI) drops input sent to a window that runs with more rights than we do, so a
    /// fix would silently do nothing. Say so instead.
    fn elevated_target() -> bool {
        // SAFETY: plain queries; `pid` is a valid out-parameter.
        let pid = unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid
        };
        process_elevated(Some(pid)) == Some(true) && process_elevated(None) != Some(true)
    }

    /// The file name of the program that owns the foreground window, lower-cased.
    fn foreground_exe() -> Option<String> {
        // SAFETY: the handle is closed before returning; `buf` and `len` are valid and `len`
        // starts as the buffer's capacity, as QueryFullProcessImageNameW requires.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(process);
            (ok != 0).then(|| exe_name(&String::from_utf16_lossy(&buf[..len as usize])))
        }
    }

    pub fn send(c: Combo) -> Result<(), String> {
        release_modifiers();
        // In a console Ctrl+C is an interrupt, not a copy: it would stop whatever is running.
        if foreground_exe().is_some_and(|n| is_terminal_exe(&n)) {
            return Err("Sparkpen does not work in terminals: Ctrl+C there would stop the running program".into());
        }
        if elevated_target() {
            return Err("that app is running as administrator, so Sparkpen cannot copy or paste in it".into());
        }
        let key = match c {
            Combo::Copy => VK_C,
            Combo::Paste => VK_V,
        };
        // One batch, so nothing the user types can land between the modifier and the key.
        send_events(&[
            key_event(VK_CONTROL, false),
            key_event(key, false),
            key_event(key, true),
            key_event(VK_CONTROL, true),
        ])
    }

    /// The foreground window's handle as a decimal string, used the way the X11 window id is.
    pub fn active_window() -> Option<String> {
        // SAFETY: a plain query.
        let hwnd = unsafe { GetForegroundWindow() };
        (!hwnd.is_null()).then(|| (hwnd as usize).to_string())
    }

    /// Whether `id` is a window of this very process (the pill, the settings window). The flow
    /// compares the foreground window with `app_id()` to avoid re-activating ourselves, and a
    /// window handle never equals the bundle identifier, so it asks this first.
    pub fn is_own_window(id: &str) -> bool {
        let Some(n) = parse_window_id(id) else { return false };
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid out-parameter; a stale handle just yields thread id 0.
        unsafe { GetWindowThreadProcessId(n as HWND, &mut pid) != 0 && pid == GetCurrentProcessId() }
    }

    /// Bring a window back to the front, bounded. Windows only lets the process that owns the
    /// foreground (or the last input) take it, so attach to the foreground thread's input queue
    /// for the call. A synthetic Alt tap is the other well-known trick, but it opens the menu
    /// bar of the app we are trying to type into.
    pub fn focus_window(id: &str) -> Result<(), String> {
        let handle = parse_window_id(id).ok_or_else(|| "unrecognised window id".to_string())? as HWND;
        // SAFETY: the handle is only passed to window functions, which reject a stale one.
        unsafe {
            if IsWindow(handle) == 0 {
                return Err("target window is gone".into());
            }
            if GetForegroundWindow() != handle {
                if IsIconic(handle) != 0 {
                    ShowWindow(handle, SW_RESTORE);
                }
                let current = GetCurrentThreadId();
                let foreground = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
                // Never attach to a frozen app: SetForegroundWindow would then block this thread.
                let hung = IsHungAppWindow(GetForegroundWindow()) != 0;
                let attached =
                    !hung && foreground != 0 && foreground != current && AttachThreadInput(current, foreground, 1) != 0;
                BringWindowToTop(handle);
                SetForegroundWindow(handle);
                if attached {
                    AttachThreadInput(current, foreground, 0);
                }
            }
        }
        let start = Instant::now();
        // SAFETY: a plain query.
        while unsafe { GetForegroundWindow() } != handle {
            if start.elapsed() > Duration::from_secs(2) {
                return Err("target window would not activate".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(120));
        Ok(())
    }

    /// Windows needs no permission and no helper tool for synthetic input.
    pub fn dependencies_ok() -> Result<(), String> {
        Ok(())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod imp {
    use super::*;
    pub fn release_modifiers() {}
    pub fn send(_c: Combo) -> Result<(), String> {
        Err("unsupported platform".into())
    }
    pub fn active_window() -> Option<String> {
        None
    }
    pub fn focus_window(_id: &str) -> Result<(), String> {
        Err("unsupported platform".into())
    }
    pub fn dependencies_ok() -> Result<(), String> {
        Err("only Windows, macOS and Linux (X11) are supported".into())
    }
}

/// `C:\\Windows\\System32\\cmd.exe` → `cmd.exe`. Both slash styles, lower-cased.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase()
}

/// Programs that are consoles: Ctrl+C interrupts the running command instead of copying.
/// Editors with an integrated terminal (VS Code) cannot be told apart by program name, and a
/// terminal inside them still copies a selection with Ctrl+C when text is selected.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn is_terminal_exe(name: &str) -> bool {
    const TERMINALS: [&str; 10] = [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "conhost.exe",
        "windowsterminal.exe",
        "openconsole.exe",
        "wt.exe",
        "mintty.exe",
        "alacritty.exe",
        "wezterm-gui.exe",
    ];
    TERMINALS.contains(&name.to_ascii_lowercase().as_str())
}

/// A window id as `active_window` prints it: a plain decimal number. Anything else is refused
/// rather than guessed at. Pure, so it is unit-tested on every platform.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn parse_window_id(id: &str) -> Option<usize> {
    let n: usize = id.trim().parse().ok()?;
    (n != 0).then_some(n)
}

pub use imp::{active_window, dependencies_ok, focus_window, send};

/// True when `id` (from `active_window`) is one of our own windows. Only Windows needs this:
/// macOS ids are the bundle id itself, which the flow already compares with.
pub fn is_own_window(id: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        imp::is_own_window(id)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = id;
        false
    }
}

/// Why the desktop session cannot work, if it cannot. Sparkpen sends its copy and paste with
/// X11 tools, and Wayland (the default on current Ubuntu) forbids one app typing into another,
/// so in most apps it would install fine and then silently do nothing. Pure, so it is
/// unit-tested.
///
/// Wayland means `XDG_SESSION_TYPE=wayland`, or a compositor started from a text console
/// (Sway, Hyprland), where the type is `tty` or unset but `WAYLAND_DISPLAY` is set. An explicit
/// `x11` always wins, so an X11 session that inherited a stray `WAYLAND_DISPLAY` is left alone.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn session_problem(xdg_session_type: Option<&str>, wayland_display: Option<&str>) -> Option<String> {
    let session = xdg_session_type.unwrap_or("");
    let wayland = session.eq_ignore_ascii_case("wayland")
        || (!session.eq_ignore_ascii_case("x11") && wayland_display.is_some_and(|d| !d.is_empty()));
    wayland.then(|| {
        "This desktop uses Wayland, which does not let Sparkpen copy and paste for you in most apps. Sparkpen needs an \
         X11 session: log out and, if your sign-in screen offers it, pick \"Ubuntu on Xorg\" (or an X11 desktop such \
         as Xfce), then start Sparkpen again."
            .to_string()
    })
}

/// True on a Linux Wayland session. Always false elsewhere.
pub fn is_wayland() -> bool {
    #[cfg(target_os = "linux")]
    {
        session_problem(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        )
        .is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// macOS only: show the system Accessibility dialog and register the app in the list. There is
/// no stub elsewhere: the only caller is itself macOS-only, and an unused one fails Linux CI.
#[cfg(target_os = "macos")]
pub use imp::request_accessibility;

/// Whether macOS has granted this process Accessibility (needed for synthetic keys). Reads the
/// trust bit without prompting. `None` on platforms where there is no such permission.
#[cfg(target_os = "macos")]
pub fn accessibility_trusted() -> Option<bool> {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    // SAFETY: a plain query with no arguments and no side effects.
    Some(unsafe { AXIsProcessTrusted() })
}

#[cfg(not(target_os = "macos"))]
pub fn accessibility_trusted() -> Option<bool> {
    None
}

#[cfg(test)]
mod session_tests {
    use super::session_problem;

    #[test]
    fn wayland_is_a_problem_whatever_its_case() {
        assert!(session_problem(Some("wayland"), None).is_some());
        assert!(session_problem(Some("Wayland"), Some("")).is_some());
        let msg = session_problem(Some("wayland"), Some("wayland-0")).unwrap();
        assert!(msg.contains("X11") && msg.contains("Xorg"));
    }

    #[test]
    fn x11_tty_and_unset_are_fine_without_a_wayland_display() {
        assert!(session_problem(Some("x11"), None).is_none());
        assert!(session_problem(Some("tty"), None).is_none());
        assert!(session_problem(Some(""), Some("")).is_none());
        assert!(session_problem(None, None).is_none());
    }

    #[test]
    fn a_compositor_started_from_a_console_counts_as_wayland() {
        assert!(session_problem(Some("tty"), Some("wayland-1")).is_some());
        assert!(session_problem(None, Some("wayland-0")).is_some());
    }

    #[test]
    fn an_explicit_x11_session_wins_over_a_stray_wayland_display() {
        assert!(session_problem(Some("x11"), Some("wayland-0")).is_none());
        assert!(session_problem(Some("X11"), Some("wayland-0")).is_none());
    }
}

#[cfg(test)]
mod window_id_tests {
    use super::{exe_name, is_terminal_exe, parse_window_id};

    #[test]
    fn exe_name_takes_the_last_path_part() {
        assert_eq!(exe_name(r"C:\Windows\System32\CMD.exe"), "cmd.exe");
        assert_eq!(exe_name("C:/Program Files/PowerShell/7/pwsh.exe"), "pwsh.exe");
        assert_eq!(exe_name("notepad.exe"), "notepad.exe");
    }

    #[test]
    fn consoles_are_terminals_and_editors_are_not() {
        for t in ["cmd.exe", "PowerShell.exe", "pwsh.exe", "WindowsTerminal.exe", "conhost.exe"] {
            assert!(is_terminal_exe(t), "{t}");
        }
        for n in ["notepad.exe", "code.exe", "chrome.exe", "winword.exe", "cmdx.exe"] {
            assert!(!is_terminal_exe(n), "{n}");
        }
    }

    #[test]
    fn accepts_a_plain_decimal_handle() {
        assert_eq!(parse_window_id("133092"), Some(133092));
        assert_eq!(parse_window_id(" 42\n"), Some(42));
    }

    #[test]
    fn refuses_anything_else() {
        for bad in ["", "0", "-5", "0x1f", "12 34", "abc", "1;2"] {
            assert_eq!(parse_window_id(bad), None, "{bad:?}");
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::imp::{is_safe_bundle_id, parse_bundle_id};

    #[test]
    fn parses_lsappinfo_bundle_id() {
        assert_eq!(
            parse_bundle_id("\"CFBundleIdentifier\"=\"com.apple.TextEdit\"\n").as_deref(),
            Some("com.apple.TextEdit")
        );
        assert_eq!(parse_bundle_id("\"CFBundleIdentifier\"=[ NULL ]"), None);
        assert_eq!(parse_bundle_id(""), None);
    }

    #[test]
    fn only_plain_bundle_ids_reach_applescript() {
        assert!(is_safe_bundle_id("com.apple.TextEdit"));
        assert!(is_safe_bundle_id("org.my-app_2.Beta"));
        for bad in ["", "a\" to quit\" & \"", "com.x\ny", "com x", "é.app", "a;b"] {
            assert!(!is_safe_bundle_id(bad), "{bad:?}");
        }
    }
}
