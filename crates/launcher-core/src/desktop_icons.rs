//! Reads and sets where icons sit on the Windows desktop.
//!
//! The desktop is an Explorer folder view. We reach it the documented way
//! (`IShellWindows::FindWindowSW(SWC_DESKTOP)` → `IShellBrowser` →
//! `IFolderView`) and use `GetItemPosition` / `SelectAndPositionItems`.
//! Items are matched by their full path, because the user's and the public
//! desktop can hold files of the same name.
//!
//! Positions are only a convenience: every function here fails soft and
//! returns "nothing done" when Explorer isn't running, auto-arrange is on,
//! or the item isn't visible yet. On other OSes they are no-ops.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// An icon position in desktop view coordinates (pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconPosition {
    pub x: i32,
    pub y: i32,
}

/// How often an icon is moved before we accept where Explorer put it.
const MAX_TRIES: u32 = 2;

/// Lowercased full path, the key used to match desktop items.
pub fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Positions of all items on the desktop, keyed by [`key`] of their path.
pub fn read_positions() -> HashMap<String, IconPosition> {
    run_on_sta(imp::read_layout)
        .map(|l| l.icons)
        .unwrap_or_default()
}

/// Puts icons (full paths) back to the given positions. If a spot is taken,
/// the nearest free one is used; for equal spots the earlier item wins.
///
/// Explorer notices new files with a short delay, so this retries until every
/// icon was placed or the timeout ran out. Blocks; call it in the background.
pub fn place_when_visible(items: Vec<(PathBuf, IconPosition)>, timeout: Duration) {
    // One at a time: two runs at once could pick the same free spot.
    static RUNNING: Mutex<()> = Mutex::new(());
    let _running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());

    let deadline = Instant::now() + timeout;
    let mut left: Vec<(String, IconPosition)> =
        items.into_iter().map(|(p, pos)| (key(&p), pos)).collect();
    let mut tries: HashMap<String, u32> = HashMap::new();
    while !left.is_empty() {
        if let Some(layout) = run_on_sta(imp::read_layout) {
            let targets = plan(&layout, &left);
            if !targets.is_empty() {
                let moves = targets.clone();
                run_on_sta(move || imp::set_positions(&moves));
                // Explorer may put an icon elsewhere, e.g. because another one
                // was still in the way. Look where it really ended up.
                let after = read_positions();
                for (name, target) in targets {
                    let tries = tries.entry(name.clone()).or_default();
                    *tries += 1;
                    let landed = after
                        .get(&name)
                        .is_some_and(|p| overlaps(*p, target, layout.grid, 0.5));
                    if landed || *tries >= MAX_TRIES {
                        left.retain(|(n, _)| *n != name);
                    }
                }
            }
        }
        if left.is_empty() || Instant::now() >= deadline || !cfg!(windows) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// A screen area icons may be placed in (a monitor without its taskbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// What the desktop looks like right now.
#[derive(Debug, Clone)]
struct Layout {
    icons: HashMap<String, IconPosition>,
    /// Distance between two neighbouring icons.
    grid: IconPosition,
    areas: Vec<Area>,
}

/// Decides where each wanted icon goes and returns the ones that can be moved
/// now. Wanted icons that aren't visible yet still reserve their spot.
fn plan(layout: &Layout, wanted: &[(String, IconPosition)]) -> Vec<(String, IconPosition)> {
    let moving: HashSet<&str> = wanted.iter().map(|(n, _)| n.as_str()).collect();
    let mut taken: Vec<IconPosition> = layout
        .icons
        .iter()
        .filter(|(n, _)| !moving.contains(n.as_str()))
        .map(|(_, p)| *p)
        .collect();
    let mut out = Vec::new();
    for (name, pos) in wanted {
        let spot = free_spot(*pos, &taken, layout.grid, &layout.areas);
        taken.push(spot);
        if layout.icons.contains_key(name) {
            out.push((name.clone(), spot));
        }
    }
    out
}

/// `pos` if nothing lies there, otherwise the nearest free grid spot. Falls
/// back to `pos` when the desktop is full.
fn free_spot(
    pos: IconPosition,
    taken: &[IconPosition],
    grid: IconPosition,
    areas: &[Area],
) -> IconPosition {
    if !taken.iter().any(|t| overlaps(*t, pos, grid, 0.5)) {
        return pos;
    }
    let mut best: Option<((i64, bool, bool), IconPosition)> = None;
    for a in areas {
        // Grid steps from `pos` whose whole cell lies in the area.
        let columns = steps(a.left - pos.x, a.right - grid.x - pos.x, grid.x);
        for kx in columns {
            for ky in steps(a.top - pos.y, a.bottom - grid.y - pos.y, grid.y) {
                let spot = IconPosition {
                    x: pos.x + kx * grid.x,
                    y: pos.y + ky * grid.y,
                };
                // Stricter than above: a new spot shouldn't touch a neighbour,
                // but icons may sit a few pixels off the grid.
                if taken.iter().any(|t| overlaps(*t, spot, grid, 0.75)) {
                    continue;
                }
                let (dx, dy) = (i64::from(spot.x - pos.x), i64::from(spot.y - pos.y));
                // Nearest first; for equal distances below, then to the right.
                let rank = (dx * dx + dy * dy, dy < 0, dx < 0);
                if best.is_none_or(|(b, _)| rank < b) {
                    best = Some((rank, spot));
                }
            }
        }
    }
    best.map_or(pos, |(_, spot)| spot)
}

/// All `k` with `min <= k * step <= max`.
fn steps(min: i32, max: i32, step: i32) -> std::ops::RangeInclusive<i32> {
    -(-min).div_euclid(step)..=max.div_euclid(step)
}

/// Whether two icons are closer than `share` of a grid cell on both axes.
fn overlaps(a: IconPosition, b: IconPosition, grid: IconPosition, share: f64) -> bool {
    f64::from((a.x - b.x).abs()) < f64::from(grid.x) * share
        && f64::from((a.y - b.y).abs()) < f64::from(grid.y) * share
}

/// Runs `f` on a fresh thread with its own single-threaded COM apartment, so
/// callers don't need to care which thread (or apartment) they are on.
fn run_on_sta<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    std::thread::spawn(move || {
        let _com = imp::ComGuard::init();
        f()
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::mem::ManuallyDrop;
    use std::path::Path;

    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, ScreenToClient,
    };
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, IServiceProvider,
    };
    use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VT_I4};
    use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
    use windows::Win32::UI::Shell::{
        CSIDL_DESKTOP, IEnumIDList, IFolderView, IShellBrowser, IShellFolder, IShellView,
        IShellWindows, SHGDN_FORPARSING, SID_STopLevelBrowser, SVGIO_ALLVIEW, SVSI_POSITIONITEM,
        SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows, StrRetToStrW,
    };
    use windows::core::{BOOL, Interface, PWSTR};

    use super::{Area, IconPosition, Layout, key};

    /// Used when Explorer doesn't tell the icon spacing.
    const DEFAULT_GRID: IconPosition = IconPosition { x: 76, y: 100 };

    pub struct ComGuard(bool);

    impl ComGuard {
        pub fn init() -> Self {
            // SAFETY: plain COM initialisation of this (fresh) thread.
            Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: paired with the successful CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Frees a PIDL returned by the shell when dropped.
    struct Pidl(*mut ITEMIDLIST);

    impl Drop for Pidl {
        fn drop(&mut self) {
            // SAFETY: the pointer came from IEnumIDList::Next (CoTaskMemAlloc).
            unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
        }
    }

    fn desktop_view() -> windows::core::Result<IFolderView> {
        // SAFETY: standard COM calls; all out-values are owned wrappers.
        unsafe {
            let windows: IShellWindows =
                CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let loc = VARIANT {
                Anonymous: VARIANT_0 {
                    Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                        vt: VT_I4,
                        Anonymous: windows::Win32::System::Variant::VARIANT_0_0_0 {
                            lVal: CSIDL_DESKTOP as i32,
                        },
                        ..Default::default()
                    }),
                },
            };
            let empty = VARIANT::default();
            let mut hwnd = 0i32;
            let dispatch =
                windows.FindWindowSW(&loc, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let provider: IServiceProvider = dispatch.cast()?;
            let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser)?;
            browser.QueryActiveShellView()?.cast()
        }
    }

    /// All items in the view with the [`key`] of their full path.
    fn items(view: &IFolderView) -> windows::core::Result<Vec<(String, Pidl)>> {
        // SAFETY: COM calls on a live view; PIDLs are freed by `Pidl`.
        unsafe {
            let folder: IShellFolder = view.GetFolder()?;
            let list: IEnumIDList = view.Items(SVGIO_ALLVIEW)?;
            let mut out = Vec::new();
            loop {
                let mut buf = [std::ptr::null_mut(); 1];
                let mut fetched = 0u32;
                if list.Next(&mut buf, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                let pidl = Pidl(buf[0]);
                let mut name = STRRET::default();
                if folder
                    .GetDisplayNameOf(pidl.0, SHGDN_FORPARSING, &mut name)
                    .is_err()
                {
                    continue;
                }
                let mut text = PWSTR::null();
                if StrRetToStrW(&mut name, Some(pidl.0), &mut text).is_err() {
                    continue;
                }
                let s = text.to_string().unwrap_or_default();
                CoTaskMemFree(Some(text.0 as *const _));
                out.push((key(Path::new(&s)), pidl));
            }
            Ok(out)
        }
    }

    /// The usable area of every monitor in client coordinates of `hwnd`.
    fn work_areas(hwnd: HWND) -> Vec<Area> {
        unsafe extern "system" fn collect(
            monitor: HMONITOR,
            _: HDC,
            _: *mut RECT,
            out: LPARAM,
        ) -> BOOL {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: `out` is the vector passed below, which outlives the call.
            unsafe {
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    (*(out.0 as *mut Vec<RECT>)).push(info.rcWork);
                }
            }
            true.into()
        }

        let mut rects: Vec<RECT> = Vec::new();
        let mut origin = POINT::default();
        // SAFETY: the callback only runs during the call and gets a valid pointer.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut rects as isize));
            if !ScreenToClient(hwnd, &mut origin).as_bool() {
                return Vec::new();
            }
        }
        rects
            .into_iter()
            .map(|r| Area {
                left: r.left + origin.x,
                top: r.top + origin.y,
                right: r.right + origin.x,
                bottom: r.bottom + origin.y,
            })
            .collect()
    }

    pub fn read_layout() -> Option<Layout> {
        let view = desktop_view().ok()?;
        let mut icons = HashMap::new();
        for (name, pidl) in items(&view).ok()? {
            // SAFETY: pidl belongs to this view.
            if let Ok(p) = unsafe { view.GetItemPosition(pidl.0) } {
                icons.insert(name, IconPosition { x: p.x, y: p.y });
            }
        }
        let mut spacing = POINT::default();
        // SAFETY: plain COM calls on a live view.
        let (known, hwnd) = unsafe {
            (
                view.GetSpacing(&mut spacing).is_ok(),
                view.cast::<IShellView>().and_then(|v| v.GetWindow()),
            )
        };
        Some(Layout {
            icons,
            grid: if known && spacing.x > 0 && spacing.y > 0 {
                IconPosition {
                    x: spacing.x,
                    y: spacing.y,
                }
            } else {
                DEFAULT_GRID
            },
            areas: hwnd.map(work_areas).unwrap_or_default(),
        })
    }

    /// Moves icons (by [`key`]) to exactly these positions.
    pub fn set_positions(targets: &[(String, IconPosition)]) -> Option<()> {
        let view = desktop_view().ok()?;
        let mut items: HashMap<String, Pidl> = items(&view).ok()?.into_iter().collect();
        for (name, pos) in targets {
            let Some(pidl) = items.remove(name) else {
                continue;
            };
            let pt = POINT { x: pos.x, y: pos.y };
            let apidl = [pidl.0 as *const ITEMIDLIST];
            // SAFETY: one PIDL of this view and one point, as the API expects.
            // Errors are fine: the caller checks where the icon ended up.
            let _ = unsafe {
                view.SelectAndPositionItems(
                    1,
                    apidl.as_ptr(),
                    Some(&pt),
                    SVSI_POSITIONITEM.0 as u32,
                )
            };
        }
        Some(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{IconPosition, Layout};

    pub struct ComGuard;

    impl ComGuard {
        pub fn init() -> Self {
            Self
        }
    }

    pub fn read_layout() -> Option<Layout> {
        None
    }

    pub fn set_positions(_: &[(String, IconPosition)]) -> Option<()> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: IconPosition = IconPosition { x: 100, y: 100 };

    fn at(x: i32, y: i32) -> IconPosition {
        IconPosition { x, y }
    }

    fn layout(icons: &[(&str, IconPosition)], areas: &[(i32, i32, i32, i32)]) -> Layout {
        Layout {
            icons: icons.iter().map(|(n, p)| (n.to_string(), *p)).collect(),
            grid: GRID,
            areas: areas
                .iter()
                .map(|&(left, top, right, bottom)| Area {
                    left,
                    top,
                    right,
                    bottom,
                })
                .collect(),
        }
    }

    fn wanted(items: &[(&str, IconPosition)]) -> Vec<(String, IconPosition)> {
        items.iter().map(|(n, p)| (n.to_string(), *p)).collect()
    }

    const SCREEN: (i32, i32, i32, i32) = (0, 0, 1000, 500);

    #[test]
    fn keys_ignore_case_but_not_the_folder() {
        assert_eq!(
            key(Path::new("C:/Users/Ali/Desktop/Game.LNK")),
            key(Path::new("c:/users/ali/desktop/game.lnk"))
        );
        assert_ne!(
            key(Path::new("C:/Users/Ali/Desktop/Game.lnk")),
            key(Path::new("C:/Users/Public/Desktop/Game.lnk"))
        );
    }

    #[test]
    fn free_old_spot_is_used_exactly() {
        // Neither a neighbour nor a spot off the grid changes anything.
        let l = layout(&[("a", at(0, 0)), ("n", at(237, 255))], &[SCREEN]);
        let w = wanted(&[("a", at(237, 155))]);
        assert_eq!(plan(&l, &w), w);
    }

    #[test]
    fn taken_spot_moves_to_the_nearest_free_one() {
        let l = layout(&[("a", at(900, 400)), ("other", at(200, 200))], &[SCREEN]);
        let w = wanted(&[("a", at(200, 200))]);
        assert_eq!(plan(&l, &w), wanted(&[("a", at(200, 300))]));

        let l = layout(
            &[
                ("a", at(900, 400)),
                ("other", at(203, 198)),
                ("below", at(200, 300)),
            ],
            &[SCREEN],
        );
        assert_eq!(plan(&l, &w), wanted(&[("a", at(300, 200))]));
    }

    #[test]
    fn same_old_spot_goes_to_the_first_item() {
        let l = layout(&[("a", at(0, 0)), ("b", at(0, 100))], &[SCREEN]);
        let w = wanted(&[("b", at(300, 0)), ("a", at(300, 0))]);
        assert_eq!(
            plan(&l, &w),
            wanted(&[("b", at(300, 0)), ("a", at(300, 100))])
        );
    }

    #[test]
    fn invisible_icons_keep_their_spot_reserved() {
        let l = layout(&[("a", at(0, 0))], &[SCREEN]);
        let w = wanted(&[("b", at(300, 0)), ("a", at(300, 0))]);
        assert_eq!(plan(&l, &w), wanted(&[("a", at(300, 100))]));
    }

    #[test]
    fn icons_about_to_move_do_not_block() {
        let l = layout(&[("a", at(100, 0)), ("b", at(0, 0))], &[SCREEN]);
        let w = wanted(&[("a", at(0, 0)), ("b", at(100, 0))]);
        assert_eq!(plan(&l, &w), w);
    }

    #[test]
    fn stays_on_screen_and_uses_other_monitors_when_full() {
        // Bottom row: no room below, so to the side or above.
        let l = layout(&[("a", at(0, 0)), ("x", at(0, 400))], &[SCREEN]);
        let w = wanted(&[("a", at(0, 400))]);
        assert_eq!(plan(&l, &w), wanted(&[("a", at(100, 400))]));

        // One cell per monitor, the second one left of the first.
        let l = layout(
            &[("a", at(0, 0)), ("x", at(0, 0))],
            &[(0, 0, 100, 100), (-300, 0, -200, 100)],
        );
        let w = wanted(&[("a", at(0, 0))]);
        assert_eq!(plan(&l, &w), wanted(&[("a", at(-300, 0))]));
    }

    #[test]
    fn full_desktop_keeps_the_old_spot() {
        let l = layout(&[("a", at(50, 0)), ("x", at(0, 0))], &[(0, 0, 100, 100)]);
        let w = wanted(&[("a", at(0, 0))]);
        assert_eq!(plan(&l, &w), w);
    }

    #[test]
    fn soft_fails_without_a_desktop() {
        // In CI/Linux there is no Explorer desktop: nothing happens, no panic.
        if cfg!(windows) {
            return;
        }
        assert!(read_positions().is_empty());
        place_when_visible(vec![("x.lnk".into(), at(1, 2))], Duration::from_millis(10));
    }

    #[test]
    fn position_serializes_compactly() {
        let p = at(10, -4);
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"x":10,"y":-4}"#);
    }
}
