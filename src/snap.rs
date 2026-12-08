use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetTopWindow, GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, GWL_EXSTYLE,
    GW_CHILD, GW_HWNDNEXT, WS_EX_TRANSPARENT,
};

use crate::geom::{Point, Rect};

const MAX_DEPTH: usize = 16;
const MAX_NODES: usize = 20_000;

#[derive(Debug, Clone)]
pub struct Node {
    pub rect: Rect,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, Default)]
pub struct SnapTree {
    pub monitors: Vec<Rect>,
    pub tops: Vec<Node>,
}

impl SnapTree {
    pub fn build(virtual_rect: Rect) -> Self {
        let monitors = enum_monitors();
        let mut tops = Vec::new();
        let mut total_nodes = 0usize;

        unsafe {
            let mut hwnd = GetTopWindow(null_mut());
            while !hwnd.is_null() && total_nodes < MAX_NODES {
                if let Some(rect) = top_window_rect(hwnd, virtual_rect) {
                    total_nodes += 1;
                    let mut children = Vec::new();
                    collect_children(hwnd, rect, 1, &mut total_nodes, &mut children);
                    tops.push(Node { rect, children });
                }
                hwnd = GetWindow(hwnd, GW_HWNDNEXT);
            }
        }

        Self { monitors, tops }
    }

    pub fn node_count(&self) -> usize {
        fn count_list(nodes: &[Node]) -> usize {
            nodes.iter().map(|n| 1 + count_list(&n.children)).sum()
        }
        count_list(&self.tops)
    }

    pub fn offset_all(&mut self, dx: i32, dy: i32) {
        fn offset_nodes(nodes: &mut [Node], dx: i32, dy: i32) {
            for n in nodes {
                n.rect = n.rect.offset(dx, dy);
                offset_nodes(&mut n.children, dx, dy);
            }
        }
        for m in &mut self.monitors {
            *m = m.offset(dx, dy);
        }
        offset_nodes(&mut self.tops, dx, dy);
    }

    /// Returns snap hierarchy under `pt` from broadest (monitor) to deepest child,
    /// removing consecutive duplicates.
    pub fn hit_chain(&self, pt: Point) -> Vec<Rect> {
        let mut chain = Vec::new();
        if let Some(&mon) = self.monitors.iter().find(|r| r.contains(pt)) {
            chain.push(mon);
        }
        if let Some(top) = self.tops.iter().find(|n| n.rect.contains(pt)) {
            push_unique(&mut chain, top.rect);
            let mut cur = top;
            while let Some(child) = cur.children.iter().find(|c| c.rect.contains(pt)) {
                push_unique(&mut chain, child.rect);
                cur = child;
            }
        }
        chain
    }
}

fn push_unique(vec: &mut Vec<Rect>, r: Rect) {
    if vec.last().copied() != Some(r) {
        vec.push(r);
    }
}

fn rect_from_win(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<Rect>);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let r = rect_from_win(mi.rcMonitor);
        if !r.is_empty() {
            list.push(r);
        }
    }
    1
}

fn enum_monitors() -> Vec<Rect> {
    let mut list = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null_mut(),
            Some(enum_monitors_proc),
            (&mut list as *mut Vec<Rect>) as LPARAM,
        );
    }
    list
}

unsafe fn top_window_rect(hwnd: HWND, virtual_rect: Rect) -> Option<Rect> {
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return None;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TRANSPARENT) != 0 {
        return None;
    }
    let mut cloaked: u32 = 0;
    let hr = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32) as *mut c_void,
        std::mem::size_of::<u32>() as u32,
    );
    if hr == 0 && cloaked != 0 {
        return None;
    }

    let mut wr: RECT = std::mem::zeroed();
    let got_dwm = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut wr as *mut RECT) as *mut c_void,
        std::mem::size_of::<RECT>() as u32,
    ) == 0;
    if !got_dwm && GetWindowRect(hwnd, &mut wr) == 0 {
        return None;
    }
    let rect = rect_from_win(wr).intersect(virtual_rect);
    if rect.is_empty() {
        None
    } else {
        Some(rect)
    }
}

unsafe fn collect_children(
    parent: HWND,
    parent_rect: Rect,
    depth: usize,
    total_nodes: &mut usize,
    out: &mut Vec<Node>,
) {
    if depth >= MAX_DEPTH || *total_nodes >= MAX_NODES {
        return;
    }
    let mut child = GetWindow(parent, GW_CHILD);
    while !child.is_null() && *total_nodes < MAX_NODES {
        if IsWindowVisible(child) != 0 {
            let mut wr: RECT = std::mem::zeroed();
            if GetWindowRect(child, &mut wr) != 0 {
                let rect = rect_from_win(wr).intersect(parent_rect);
                if !rect.is_empty() {
                    *total_nodes += 1;
                    let mut grandchildren = Vec::new();
                    collect_children(child, rect, depth + 1, total_nodes, &mut grandchildren);
                    out.push(Node {
                        rect,
                        children: grandchildren,
                    });
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_chain_picks_topmost_descends_and_dedupes() {
        let tree = SnapTree {
            monitors: vec![Rect::new(0, 0, 1920, 1080)],
            tops: vec![
                Node {
                    rect: Rect::new(100, 100, 800, 600),
                    children: vec![
                        Node {
                            rect: Rect::new(100, 100, 800, 600), // same rect as parent -> dedupe
                            children: vec![Node {
                                rect: Rect::new(120, 120, 300, 200),
                                children: vec![],
                            }],
                        },
                        Node {
                            rect: Rect::new(400, 200, 700, 500),
                            children: vec![],
                        },
                    ],
                },
                Node {
                    rect: Rect::new(50, 50, 900, 700), // behind first top
                    children: vec![],
                },
            ],
        };

        let chain = tree.hit_chain(Point::new(150, 150));
        assert_eq!(
            chain,
            vec![
                Rect::new(0, 0, 1920, 1080),
                Rect::new(100, 100, 800, 600),
                Rect::new(120, 120, 300, 200),
            ]
        );

        let chain_back = tree.hit_chain(Point::new(60, 60));
        assert_eq!(
            chain_back,
            vec![Rect::new(0, 0, 1920, 1080), Rect::new(50, 50, 900, 700)]
        );

        let chain_out = tree.hit_chain(Point::new(-10, -10));
        assert!(chain_out.is_empty());
    }
}
