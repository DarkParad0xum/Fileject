//! Toolbar and list icons drawn with shapes (own designs,
//! Tango-style set; no artwork copied).

use crate::iconui::Art;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

fn gray(c: Color32, enabled: bool) -> Color32 {
    if enabled {
        c
    } else {
        let l = ((c.r() as u32 * 30 + c.g() as u32 * 59 + c.b() as u32 * 11) / 100) as u8;
        let l = 150u8.saturating_add(l / 3);
        Color32::from_rgb(l, l, l)
    }
}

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
    if crate::style::modern() {
        return crate::iconui::paint(p, r, Art::Folder, true);
    }
    let x = r.left();
    let y = r.top();
    let s = r.height() / 16.0;
    let back = Color32::from_rgb(0xe8, 0xb4, 0x3c);
    let front = Color32::from_rgb(0xff, 0xd9, 0x6e);
    p.rect_filled(Rect::from_min_size(pos2(x + 1.0 * s, y + 3.0 * s), vec2(6.0 * s, 3.0 * s)), 1.0, back);
    p.rect_filled(Rect::from_min_size(pos2(x + 1.0 * s, y + 4.0 * s), vec2(14.0 * s, 10.0 * s)), 1.0, back);
    p.rect_filled(Rect::from_min_size(pos2(x + 1.0 * s, y + 6.0 * s), vec2(14.0 * s, 8.5 * s)), 1.0, front);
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
    if crate::style::modern() {
        return crate::iconui::paint(p, r, Art::FolderUp, true);
    }
    let c = r.center();
    let s = r.height() / 16.0;
    let blue = Color32::from_rgb(0x2f, 0x6f, 0xb8);
    p.add(Shape::convex_polygon(
        vec![pos2(c.x, r.top() + 1.0 * s), pos2(c.x + 6.0 * s, r.top() + 7.0 * s), pos2(c.x - 6.0 * s, r.top() + 7.0 * s)],
        blue,
        Stroke::NONE,
    ));
    p.rect_filled(Rect::from_min_max(pos2(c.x - 2.0 * s, r.top() + 6.5 * s), pos2(c.x + 2.0 * s, r.top() + 12.0 * s)), 0.0, blue);
    p.rect_filled(Rect::from_min_max(pos2(c.x - 2.0 * s, r.top() + 11.0 * s), pos2(c.x + 7.0 * s, r.top() + 14.0 * s)), 0.0, blue);
}

pub fn drive(p: &Painter, r: Rect) {
    if crate::style::modern() {
        return crate::iconui::paint(p, r, Art::Drive, true);
    }
    let s = r.height() / 16.0;
    let body = Rect::from_min_size(pos2(r.left() + 1.0 * s, r.top() + 5.0 * s), vec2(14.0 * s, 7.0 * s));
    p.rect(body, 1.5, Color32::from_gray(210), Stroke::new(1.0, Color32::from_gray(110)), StrokeKind::Inside);
    p.circle_filled(pos2(body.right() - 3.0 * s, body.center().y), 1.2 * s, Color32::from_rgb(0x3c, 0xb0, 0x3c));
}

fn arrow_head(p: &Painter, tip: Pos2, dir: egui::Vec2, size: f32, color: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    p.add(Shape::convex_polygon(
        vec![tip, tip - d * size + n * size * 0.7, tip - d * size - n * size * 0.7],
        color,
        Stroke::NONE,
    ));
}

/// Rechner in der Seitenliste.
pub fn computer(p: &Painter, r: Rect) {
    if crate::style::modern() {
        return crate::iconui::paint(p, r, Art::Monitor, true);
    }
    draw(p, r, Icon::Connect, true);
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
    if crate::style::modern() {
        return crate::iconui::paint(p, r, art(icon), enabled);
    }
    let s = r.height() / 32.0;
    let c = r.center();
    let at = |x: f32, y: f32| pos2(r.left() + x * s, r.top() + y * s);
    match icon {
        Icon::Pause => {
            let col = gray(Color32::from_rgb(0x55, 0x75, 0xa8), enabled);
            p.rect_filled(Rect::from_min_max(at(9.0, 7.0), at(14.0, 25.0)), 1.0, col);
            p.rect_filled(Rect::from_min_max(at(18.0, 7.0), at(23.0, 25.0)), 1.0, col);
        }
        Icon::Play => {
            let col = gray(Color32::from_rgb(0x3f, 0x9b, 0x2f), enabled);
            p.add(Shape::convex_polygon(vec![at(9.0, 6.0), at(25.0, 16.0), at(9.0, 26.0)], col, Stroke::NONE));
        }
        Icon::Transfer => {
            let paper = gray(Color32::from_rgb(0xf4, 0xf4, 0xf4), enabled);
            let line = gray(Color32::from_rgb(0x88, 0x88, 0x88), enabled);
            p.rect(Rect::from_min_max(at(5.0, 4.0), at(21.0, 26.0)), 1.0, paper, Stroke::new(1.5, line), StrokeKind::Inside);
            p.rect(Rect::from_min_max(at(11.0, 8.0), at(27.0, 29.0)), 1.0, paper, Stroke::new(1.5, line), StrokeKind::Inside);
            let a = gray(Color32::from_rgb(0x3a, 0x7b, 0xd5), enabled);
            p.line_segment([at(13.0, 19.0), at(23.0, 19.0)], Stroke::new(3.0 * s, a));
            arrow_head(p, at(27.0, 19.0), vec2(1.0, 0.0), 6.0 * s, a);
        }
        Icon::Refresh => {
            let a = gray(Color32::from_rgb(0x3a, 0x87, 0xd5), enabled);
            let b = gray(Color32::from_rgb(0x4e, 0xa8, 0x3a), enabled);
            let rad = 10.0 * s;
            let arc = |from: f32, to: f32, col: Color32| {
                let pts: Vec<Pos2> = (0..=16)
                    .map(|i| {
                        let t = from + (to - from) * i as f32 / 16.0;
                        c + vec2(t.cos(), t.sin()) * rad
                    })
                    .collect();
                p.add(Shape::line(pts, Stroke::new(3.5 * s, col)));
            };
            arc(3.4, 5.9, a);
            arc(0.25, 2.75, b);
            arrow_head(p, c + vec2(5.9f32.cos(), 5.9f32.sin()) * rad + vec2(2.0, 3.0) * s, vec2(0.6, 1.0), 6.0 * s, a);
            arrow_head(p, c + vec2(2.75f32.cos(), 2.75f32.sin()) * rad + vec2(-2.0, -3.0) * s, vec2(-0.6, -1.0), 6.0 * s, b);
        }
        Icon::Home => {
            let wall = gray(Color32::from_rgb(0xf2, 0xe6, 0xc8), enabled);
            let roof = gray(Color32::from_rgb(0xc4, 0x3c, 0x2b), enabled);
            let door = gray(Color32::from_rgb(0x8a, 0x5a, 0x2b), enabled);
            p.rect(Rect::from_min_max(at(8.0, 15.0), at(24.0, 28.0)), 0.0, wall, Stroke::new(1.0, Color32::from_gray(120)), StrokeKind::Inside);
            p.add(Shape::convex_polygon(vec![at(16.0, 4.0), at(29.0, 16.0), at(3.0, 16.0)], roof, Stroke::NONE));
            p.rect_filled(Rect::from_min_max(at(13.0, 19.0), at(19.0, 28.0)), 0.0, door);
        }
        Icon::Connect | Icon::Disconnect => {
            let frame = gray(Color32::from_rgb(0x4a, 0x55, 0x66), enabled);
            let screen = gray(Color32::from_rgb(0x4f, 0x9b, 0xe8), enabled);
            p.rect_filled(Rect::from_min_max(at(3.0, 5.0), at(23.0, 20.0)), 1.5, frame);
            p.rect_filled(Rect::from_min_max(at(5.0, 7.0), at(21.0, 18.0)), 0.0, screen);
            p.rect_filled(Rect::from_min_max(at(10.0, 20.0), at(16.0, 23.0)), 0.0, frame);
            p.rect_filled(Rect::from_min_max(at(7.0, 23.0), at(19.0, 25.0)), 0.0, frame);
            let net = gray(Color32::from_rgb(0x55, 0x55, 0x55), enabled);
            p.line_segment([at(23.0, 14.0), at(29.0, 14.0)], Stroke::new(2.0 * s, net));
            p.line_segment([at(29.0, 14.0), at(29.0, 26.0)], Stroke::new(2.0 * s, net));
            if icon == Icon::Disconnect {
                let x = gray(Color32::from_rgb(0xc0, 0x2a, 0x2a), enabled);
                p.line_segment([at(19.0, 20.0), at(29.0, 30.0)], Stroke::new(3.0 * s, x));
                p.line_segment([at(29.0, 20.0), at(19.0, 30.0)], Stroke::new(3.0 * s, x));
            } else {
                p.rect_filled(Rect::from_min_max(at(26.0, 25.0), at(32.0, 30.0)), 1.0, net);
            }
        }
        Icon::Abort => {
            let col = gray(Color32::from_rgb(0xc8, 0x2c, 0x2c), enabled);
            p.line_segment([at(7.0, 7.0), at(25.0, 25.0)], Stroke::new(5.0 * s, col));
            p.line_segment([at(25.0, 7.0), at(7.0, 25.0)], Stroke::new(5.0 * s, col));
        }
        Icon::Globe => {
            let sea = gray(Color32::from_rgb(0x2f, 0x7f, 0xd8), enabled);
            let land = gray(Color32::from_rgb(0x8c, 0xc8, 0x6a), enabled);
            p.circle_filled(c, 12.0 * s, sea);
            p.add(Shape::convex_polygon(vec![at(11.0, 8.0), at(18.0, 9.0), at(17.0, 15.0), at(12.0, 17.0), at(9.0, 13.0)], land, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![at(19.0, 17.0), at(24.0, 18.0), at(22.0, 25.0), at(18.0, 23.0)], land, Stroke::NONE));
            p.circle_stroke(c, 12.0 * s, Stroke::new(1.0, gray(Color32::from_rgb(0x1d, 0x55, 0x9a), enabled)));
        }
        Icon::Terminal => {
            let frame = gray(Color32::from_rgb(0x8a, 0x93, 0xa0), enabled);
            let screen = gray(Color32::from_rgb(0x26, 0x2c, 0x36), enabled);
            let text = if enabled { Color32::from_rgb(0x7f, 0xe0, 0x7f) } else { Color32::WHITE };
            p.rect_filled(Rect::from_min_max(at(2.0, 4.0), at(30.0, 28.0)), 2.0, frame);
            p.rect_filled(Rect::from_min_max(at(4.0, 6.0), at(28.0, 26.0)), 1.0, screen);
            let w = Stroke::new(3.0 * s, text);
            p.line_segment([at(8.0, 10.0), at(14.0, 16.0)], w);
            p.line_segment([at(14.0, 16.0), at(8.0, 22.0)], w);
            p.line_segment([at(16.0, 22.0), at(24.0, 22.0)], w);
        }
        Icon::NavTree => {
            let col = gray(Color32::from_rgb(0x2f, 0x6f, 0xb8), enabled);
            let box_col = gray(Color32::from_rgb(0x8a, 0xb8, 0xe6), enabled);
            p.rect_filled(Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0)), 1.0, box_col);
            p.rect_filled(Rect::from_min_max(at(18.0, 14.0), at(30.0, 22.0)), 1.0, box_col);
            p.rect_filled(Rect::from_min_max(at(18.0, 24.0), at(30.0, 30.0)), 1.0, gray(Color32::from_rgb(0x6d, 0xb3, 0x5d), enabled));
            p.line_segment([at(8.0, 13.0), at(8.0, 27.0)], Stroke::new(2.0 * s, col));
            p.line_segment([at(8.0, 18.0), at(18.0, 18.0)], Stroke::new(2.0 * s, col));
            p.line_segment([at(8.0, 27.0), at(18.0, 27.0)], Stroke::new(2.0 * s, col));
        }
        Icon::Star => {
            let col = gray(Color32::from_rgb(0xf5, 0xa6, 0x12), enabled);
            let mut pts = Vec::new();
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rr = if i % 2 == 0 { 14.0 } else { 6.0 } * s;
                pts.push(c + vec2(a.cos(), a.sin()) * rr);
            }
            for i in 0..5 {
                let tri = vec![c, pts[i * 2], pts[(i * 2 + 1) % 10]];
                p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
                let tri = vec![c, pts[(i * 2 + 9) % 10], pts[i * 2]];
                p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            }
            p.add(Shape::closed_line(pts, Stroke::new(1.0, gray(Color32::from_rgb(0xb8, 0x6e, 0x00), enabled))));
        }
        Icon::Back => {
            let col = gray(Color32::from_rgb(0x4e, 0xa8, 0x3a), enabled);
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = std::f32::consts::PI * (1.1 + 0.9 * i as f32 / 12.0);
                    c + vec2(0.0, 3.0 * s) + vec2(t.cos(), t.sin()) * 10.0 * s
                })
                .collect();
            let tip = *pts.last().unwrap();
            p.add(Shape::line(pts, Stroke::new(4.0 * s, col)));
            arrow_head(p, tip + vec2(3.0, 5.0) * s, vec2(0.3, 1.0), 8.0 * s, col);
        }
    }
}

pub fn sort_arrow(p: &Painter, center: Pos2, ascending: bool) {
    if crate::style::modern() {
        return frameject::look::sort_arrow(p, center, crate::style::pal().weak, ascending);
    }
    let col = Color32::from_gray(150);
    let (a, b) = if ascending { (-2.0, 2.0) } else { (2.0, -2.0) };
    p.add(Shape::line(
        vec![pos2(center.x - 4.0, center.y + b), pos2(center.x, center.y + a), pos2(center.x + 4.0, center.y + b)],
        Stroke::new(1.0, col),
    ));
}

pub fn dropdown(p: &Painter, center: Pos2, enabled: bool) {
    if crate::style::modern() {
        return frameject::look::chevron(p, center, crate::style::pal().icon, enabled);
    }
    let col = if enabled { Color32::from_gray(40) } else { Color32::from_gray(150) };
    p.add(Shape::convex_polygon(
        vec![pos2(center.x - 3.5, center.y - 1.5), pos2(center.x + 3.5, center.y - 1.5), pos2(center.x, center.y + 2.0)],
        col,
        Stroke::NONE,
    ));
}

pub fn queue_arrow(p: &Painter, r: Rect, download: bool) {
    if crate::style::modern() {
        return crate::iconui::paint(p, r, if download { Art::Download } else { Art::Upload }, true);
    }
    let c = r.center();
    let col = if download { Color32::from_rgb(0x3f, 0x9b, 0x2f) } else { Color32::from_rgb(0x3a, 0x7b, 0xd5) };
    let dir = if download { vec2(-1.0, 0.0) } else { vec2(1.0, 0.0) };
    p.line_segment([c - dir * 6.0, c + dir * 3.0], Stroke::new(3.0, col));
    arrow_head(p, c + dir * 7.0, dir, 5.0, col);
}
