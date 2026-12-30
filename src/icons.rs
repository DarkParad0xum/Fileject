//! Toolbar and list icons drawn with shapes (own designs,
//! Tango-style set; no artwork copied).

use crate::iconui::Art;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Pause,
    Play,
    Transfer,
    Refresh,
    Home,
    Connect,
    Disconnect,
    Abort,
    Globe,
    NavTree,
    Star,
    Back,
    Terminal,
}

pub fn folder(p: &Painter, r: Rect) {
    crate::iconui::paint(p, r, Art::Folder, true)
}

pub fn file(p: &Painter, r: Rect, accent: Color32) {
    let s = r.height() / 16.0;
    let x = r.left() + 2.5 * s;
    let y = r.top() + 1.0 * s;
    let w = 11.0 * s;
    let h = 14.0 * s;
    let fold = 3.5 * s;
    let pts = vec![
        pos2(x, y),
        pos2(x + w - fold, y),
        pos2(x + w, y + fold),
        pos2(x + w, y + h),
        pos2(x, y + h),
    ];
    p.add(Shape::convex_polygon(pts.clone(), Color32::WHITE, Stroke::new(1.0, Color32::from_gray(130))));
    p.line_segment([pos2(x + w - fold, y), pos2(x + w - fold, y + fold)], Stroke::new(1.0, Color32::from_gray(130)));
    p.line_segment([pos2(x + w - fold, y + fold), pos2(x + w, y + fold)], Stroke::new(1.0, Color32::from_gray(130)));
    if accent != Color32::TRANSPARENT {
        p.rect_filled(Rect::from_min_size(pos2(x + 2.0 * s, y + 6.0 * s), vec2(7.0 * s, 5.0 * s)), 1.0, accent);
    } else {
        for i in 0..4 {
            let yy = y + (6.0 + i as f32 * 2.0) * s;
            p.line_segment([pos2(x + 2.0 * s, yy), pos2(x + w - 2.0 * s, yy)], Stroke::new(1.0, Color32::from_gray(190)));
        }
    }
}

/// A light colour per file type so types are easy to tell apart.
pub fn file_accent(name: &str) -> Color32 {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "zip" | "rar" | "7z" | "gz" | "tar" | "bz2" | "xz" => Color32::from_rgb(0xd9, 0xa4, 0x41),
        "exe" | "msi" | "bat" | "cmd" | "ps1" => Color32::from_rgb(0x5a, 0x8f, 0xd8),
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" => Color32::from_rgb(0x6d, 0xb3, 0x5d),
        "mp3" | "wav" | "flac" | "ogg" | "mp4" | "mkv" | "avi" | "mov" => Color32::from_rgb(0xb0, 0x63, 0xc9),
        "pdf" => Color32::from_rgb(0xd0, 0x45, 0x3c),
        "kdbx" | "key" | "pem" | "crt" => Color32::from_rgb(0x3a, 0x5c, 0x9e),
        "rdp" => Color32::from_rgb(0x2d, 0x8c, 0xc9),
        _ => Color32::TRANSPARENT,
    }
}

pub fn parent_dir(p: &Painter, r: Rect) {
    crate::iconui::paint(p, r, Art::FolderUp, true)
}

pub fn drive(p: &Painter, r: Rect) {
    crate::iconui::paint(p, r, Art::Drive, true)
}

/// Buntes Symbol zu einem Werkzeugknopf, für alle Themes.
fn art(icon: Icon) -> Art {
    match icon {
        Icon::Pause => Art::Pause,
        Icon::Play => Art::Play,
        Icon::Transfer => Art::Transfer,
        Icon::Refresh => Art::Refresh,
        Icon::Home => Art::Home,
        Icon::Connect => Art::Connect,
        Icon::Disconnect => Art::Disconnect,
        Icon::Abort => Art::Stop,
        Icon::Globe => Art::Globe,
        Icon::NavTree => Art::Tree,
        Icon::Star => Art::Star,
        Icon::Back => Art::FolderUp,
        Icon::Terminal => Art::Terminal,
    }
}

/// Draw a toolbar icon into `r` (32 px for the big toolbar, 16 px for the path row).
pub fn draw(p: &Painter, r: Rect, icon: Icon, enabled: bool) {
    crate::iconui::paint(p, r, art(icon), enabled)
}

pub fn sort_arrow(p: &Painter, center: Pos2, ascending: bool) {
    frameject::look::sort_arrow(p, center, crate::style::pal().weak, ascending)
}

pub fn dropdown(p: &Painter, center: Pos2, enabled: bool) {
    frameject::look::chevron(p, center, crate::style::pal().icon, enabled)
}

pub fn queue_arrow(p: &Painter, r: Rect, download: bool) {
    crate::iconui::paint(p, r, if download { Art::Download } else { Art::Upload }, true)
}
