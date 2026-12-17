//! Read-only window discovery for Freefall's --private NAME.
use std::{
    collections::HashMap,
    mem::size_of,
    ptr::null_mut,
    sync::{OnceLock, mpsc},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HWND, LPARAM, RECT, WAIT_TIMEOUT},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, SelectObject,
        },
    },
    Storage::FileSystem::GetDriveTypeW,
    System::{
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
        },
        WindowsProgramming::DRIVE_FIXED,
    },
    UI::WindowsAndMessaging::{
        DI_NORMAL, DestroyIcon, DrawIconEx, EnumChildWindows, EnumWindows, GWL_EXSTYLE,
        GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, HICON, IsIconic, IsWindowVisible, PrivateExtractIconsW,
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

#[derive(Clone, Debug)]
pub struct WindowEntry {
    pub app: String,
    pub title: String,
    pub pid: u32,
    pub hwnd: isize,
    pub count: usize,
    pub minimized: bool,
    pub icon: Option<(usize, Vec<u8>)>,
}

pub fn enumerate() -> Vec<WindowEntry> {
    let mut images = HashMap::new();
    let mut targets = HashMap::new();
    let mut candidates = Vec::new();
    for h in handles(null_mut()) {
        let Some(minimized) = window_state(h) else {
            continue;
        };
        let class = class_name(h);
        let mut pid = window_pid(h);
        if class == "ApplicationFrameWindow"
            && image(&mut images, pid)
                .and_then(|path| path.rsplit(['\\', '/']).next())
                .is_some_and(|file| file.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
        {
            // Only the real Store frame host may delegate its identity. The frame
            // remains the top-level HWND, but --private targets the child process.
            if let Some(child) = handles(h)
                .into_iter()
                .filter(|&child| class_name(child) == "Windows.UI.Core.CoreWindow")
                .map(window_pid)
                .find(|&owner| owner != pid)
            {
                pid = child;
            }
        }
        let Some(app) = image(&mut images, pid).and_then(app_name) else {
            continue;
        };
        let key = app.to_ascii_lowercase();
        // Freefall also sees palettes and untitled windows. Remember the PID it
        // would actually bind before filtering out non-selectable UI surfaces.
        if !minimized {
            targets.entry(key.clone()).or_insert(pid);
        }
        if pid == std::process::id() || excluded(h, &class, &key) {
            continue;
        }
        let title = caption(h);
        if title.trim().is_empty() {
            continue;
        }
        candidates.push(WindowEntry {
            app: app.to_owned(),
            title,
            pid,
            hwnd: h as isize,
            count: 1,
            minimized,
            icon: None,
        });
    }
    let mut entries = group(candidates, &targets);
    attach_icons(&mut entries, &images);
    entries
}

fn group(mut windows: Vec<WindowEntry>, targets: &HashMap<String, u32>) -> Vec<WindowEntry> {
    // Stable order within each group. Minimized windows count, but are only
    // presented as the representative when the app needs to be restored.
    windows.sort_by_key(|w| w.minimized);
    let mut result = Vec::new();
    // Include every eligible window in the count, even if a palette caused
    // another instance of this executable to be first in Freefall's probe.
    let mut counts = HashMap::<String, (usize, bool)>::new();
    for w in &windows {
        let (total, visible) = counts.entry(w.app.to_ascii_lowercase()).or_default();
        *total += 1;
        *visible |= !w.minimized;
    }
    for mut w in windows {
        let key = w.app.to_ascii_lowercase();
        let Some(&(count, visible)) = counts.get(&key) else {
            continue;
        };
        if visible && (w.minimized || targets.get(&key) != Some(&w.pid)) {
            continue;
        }
        counts.remove(&key);
        w.count = count;
        result.push(w);
    }
    result
}

fn app_name(path: &str) -> Option<&str> {
    let file = path.rsplit(['\\', '/']).next()?;
    // These are the exact two suffixes stripped by Freefall's exe_matches.
    let name = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))?;
    // Avoid offering a command-line flag, a double suffix that the client
    // strips again, or a stem rejected by the session's name validation.
    (!name.is_empty()
        && !name.starts_with('-')
        && name.trim_matches([' ', '.']) == name
        && !name.ends_with(".exe")
        && !name.ends_with(".EXE"))
    .then_some(name)
}

fn excluded(h: HWND, class: &str, app: &str) -> bool {
    let style = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
    (style & WS_EX_APPWINDOW == 0 && style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0)
        || matches!(
            class,
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "TaskSwitcherWnd"
                | "MultitaskingViewFrame"
                | "#32768"
                | "tooltips_class32"
        )
        || matches!(
            app,
            "applicationframehost"
                | "shellexperiencehost"
                | "startmenuexperiencehost"
                | "searchhost"
                | "searchapp"
                | "textinputhost"
                | "lockapp"
        )
}

fn handles(parent: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> i32 {
        // Both enumeration APIs call synchronously while the vector is live.
        unsafe { (&mut *(data as *mut Vec<HWND>)).push(h) };
        1
    }
    let mut out = Vec::new();
    let data = std::ptr::from_mut(&mut out) as LPARAM;
    unsafe {
        if parent.is_null() {
            if EnumWindows(Some(collect), data) == 0 {
                out.clear();
            }
        } else {
            EnumChildWindows(parent, Some(collect), data);
        }
    }
    out
}

fn window_state(h: HWND) -> Option<bool> {
    // Match Freefall's on_screen check, retaining minimized windows for display.
    unsafe {
        let mut cloaked = 0u32;
        if IsWindowVisible(h) == 0
            || (DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED as u32,
                std::ptr::from_mut(&mut cloaked).cast(),
                size_of::<u32>() as u32,
            ) >= 0
                && cloaked != 0)
        {
            return None;
        }
        if IsIconic(h) != 0 {
            return Some(true);
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            std::ptr::from_mut(&mut r).cast(),
            size_of::<RECT>() as u32,
        ) < 0
        {
            GetWindowRect(h, &mut r);
        }
        (r.right > r.left && r.bottom > r.top).then_some(false)
    }
}

fn window_pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n as usize])
}

fn caption(h: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(h) }.clamp(0, 32767);
    let mut buf = vec![0u16; len as usize + 1];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), len + 1) };
    String::from_utf16_lossy(&buf[..n as usize])
}

type Images = HashMap<u32, Option<String>>;

fn image(images: &mut Images, pid: u32) -> Option<&str> {
    images
        .entry(pid)
        .or_insert_with(|| process_image(pid))
        .as_deref()
}

fn process_image(pid: u32) -> Option<String> {
    // Match the process access, liveness and creation-time checks in win/probe.rs.
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let mut times = [FILETIME::default(); 4];
    unsafe {
        let p = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if p.is_null() {
            return None;
        }
        let ok = WaitForSingleObject(p, 0) == WAIT_TIMEOUT
            && GetProcessTimes(
                p,
                &mut times[0],
                &mut times[1],
                &mut times[2],
                &mut times[3],
            ) != 0
            && (times[0].dwLowDateTime != 0 || times[0].dwHighDateTime != 0)
            && QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&path[..len as usize]))
    }
}

type Icon = (usize, Vec<u8>);
type IconRequest = (Vec<String>, mpsc::Sender<(usize, Option<Icon>)>);

fn attach_icons(entries: &mut [WindowEntry], images: &Images) {
    if entries.is_empty() {
        return;
    }
    // One bounded worker for the entire process. Slow I/O cannot build up a
    // queue of refreshes or hold up the caller beyond the shared icon budget.
    static REQUESTS: OnceLock<mpsc::SyncSender<IconRequest>> = OnceLock::new();
    let worker = REQUESTS.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<IconRequest>(1);
        let _ = std::thread::Builder::new()
            .name("app-icons".into())
            .spawn(move || {
                let mut cache = HashMap::new();
                for (paths, reply) in rx {
                    cache.retain(|p, _| paths.contains(p));
                    for (i, path) in paths.into_iter().enumerate() {
                        let icon = cache.entry(path).or_insert_with_key(|p| file_icon(p));
                        let _ = reply.send((i, icon.clone()));
                    }
                }
            });
        tx
    });
    let paths = entries
        .iter()
        .map(|w| images[&w.pid].clone().unwrap_or_default())
        .collect();
    let (tx, rx) = mpsc::channel();
    if worker.try_send((paths, tx)).is_err() {
        return;
    }
    let deadline = Instant::now() + Duration::from_millis(80);
    while let Ok((i, icon)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        entries[i].icon = icon;
    }
}

const SIDE: usize = 32;

fn file_icon(path: &str) -> Option<Icon> {
    // No WM_GETICON, shell extensions, network paths or window pixels.
    let bytes = path.as_bytes();
    if bytes.get(1..3) != Some(b":\\") || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    let drive = [bytes[0] as u16, b':' as u16, b'\\' as u16, 0];
    let path: Vec<_> = path.encode_utf16().chain([0]).collect();
    let mut icon = null_mut();
    let s = SIDE as i32;
    unsafe {
        if GetDriveTypeW(drive.as_ptr()) != DRIVE_FIXED
            || PrivateExtractIconsW(path.as_ptr(), 0, s, s, &mut icon, null_mut(), 1, 0) != 1
            || icon.is_null()
        {
            return None;
        }
        let result = render_icon(icon);
        DestroyIcon(icon);
        result
    }
}

fn render_icon(icon: HICON) -> Option<Icon> {
    let s = SIDE as i32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: s,
            biHeight: -2 * s,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let mut result = None;
    // The two halves of this private top-down DIB hold the icon drawn on
    // black and white. This works with alpha icons and old AND/XOR masks.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            if !old.is_null() {
                let half = SIDE * SIDE * 4;
                let base = bits.cast::<u8>();
                base.write_bytes(0, half);
                base.add(half).write_bytes(255, half);
                let black = DrawIconEx(dc, 0, 0, icon, s, s, 0, null_mut(), DI_NORMAL);
                let white = DrawIconEx(dc, 0, s, icon, s, s, 0, null_mut(), DI_NORMAL);
                if GdiFlush() != 0 && black != 0 && white != 0 {
                    let pixels = std::slice::from_raw_parts(base, 2 * half);
                    let (dark, light) = pixels.split_at(half);
                    let rgba = dark
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(light.as_chunks::<4>().0)
                        .flat_map(|(d, l)| unblend(d, l))
                        .collect();
                    result = Some((SIDE, rgba));
                }
                SelectObject(dc, old);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
    }
    result
}

fn unblend(dark: &[u8; 4], light: &[u8; 4]) -> [u8; 4] {
    // Difference between white and black backgrounds is 1 - alpha.
    let a = 255 - light[0].saturating_sub(dark[0]);
    if a == 0 {
        return [0; 4];
    }
    let alpha = u32::from(a);
    let straight = |c: u8| ((u32::from(c) * 255 + alpha / 2) / alpha).min(255) as u8;
    [straight(dark[2]), straight(dark[1]), straight(dark[0]), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(app: &str, pid: u32, minimized: bool) -> WindowEntry {
        WindowEntry {
            app: app.into(),
            title: format!("demo {pid}"),
            pid,
            hwnd: pid as isize,
            count: 1,
            minimized,
            icon: None,
        }
    }

    #[test]
    fn names_match_the_cli() {
        assert_eq!(app_name(r"C:\Apps\msedge.exe"), Some("msedge"));
        assert_eq!(app_name("D:/软件/编辑器.dev.EXE"), Some("编辑器.dev"));
        for path in [
            "",
            ".exe",
            "test.dll",
            "demo.ExE",
            "demo.exe.exe",
            "--help.exe",
            "demo .exe",
        ] {
            assert!(app_name(path).is_none());
        }
    }

    #[test]
    fn first_visible_window_wins_and_minimized_windows_count() {
        let windows = vec![
            window("demo", 1, true),
            window("only", 2, true),
            window("other", 3, false),
            window("Demo", 4, false),
            window("DEMO", 5, false),
            window("Only", 6, true),
        ];
        let targets = HashMap::from([("demo".into(), 4), ("other".into(), 3)]);
        let list = group(windows, &targets);
        assert_eq!(list.iter().map(|w| w.pid).collect::<Vec<_>>(), [3, 4, 2]);
        assert_eq!(list[1].title, "demo 4");
        assert_eq!(list[1].count, 3);
        assert!(!list[1].minimized);
        assert_eq!(list[2].count, 2);
        assert!(list[2].minimized);
    }

    #[test]
    fn never_substitute_a_different_process_for_a_tool_window() {
        let mut windows = vec![window("Demo", 2, false), window("demo", 3, true)];
        let targets = HashMap::from([("demo".into(), 1)]);
        assert!(group(windows.clone(), &targets).is_empty());
        windows.push(window("Demo", 1, false));
        let list = group(windows, &targets);
        assert_eq!(list[0].pid, 1);
        assert_eq!(list[0].count, 3);
    }

    #[test]
    fn icon_output_is_straight_rgba() {
        assert_eq!(unblend(&[0; 4], &[255; 4]), [0; 4]);
        assert_eq!(
            unblend(&[30, 80, 180, 0], &[30, 80, 180, 0]),
            [180, 80, 30, 255]
        );
        assert_eq!(
            unblend(&[0, 64, 128, 0], &[127, 191, 255, 0]),
            [255, 128, 0, 128]
        );
        assert!(file_icon(r"\\server\share\app.exe").is_none());
    }
}
