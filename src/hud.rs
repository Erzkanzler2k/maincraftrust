// Immediate-mode 2D HUD: colored/textured quads and a tiny 5x7 bitmap font.

use crate::atlas::{t, TILE};

pub const FONT_H: f32 = 7.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

pub struct Hud {
    pub verts: Vec<HudVertex>,
    pub width: f32,
    pub height: f32,
}

#[inline]
pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r, g, b, a]
}

fn solid_uv() -> [f32; 2] {
    let col = t::SOLID as f32 % 16.0;
    let row = (t::SOLID as f32 / 16.0).floor();
    [(col + 0.5) / 16.0, (row + 0.5) / 16.0]
}

/// 5x7 glyph rows, bit 4 = leftmost pixel.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        ',' => [0, 0, 0, 0, 0, 0b00110, 0b00100],
        ':' => [0, 0b00110, 0b00110, 0, 0b00110, 0b00110, 0],
        '-' => [0, 0, 0, 0b01110, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '/' => [0b00001, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b10000],
        '\\' => [0b10000, 0b10000, 0b01000, 0b00100, 0b00010, 0b00001, 0b00001],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '*' => [0, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0],
        '\'' => [0b00100, 0b00100, 0, 0, 0, 0, 0],
        _ => [0; 7],
    }
}

impl Hud {
    pub fn new(width: f32, height: f32) -> Self {
        Self { verts: Vec::with_capacity(8192), width, height }
    }

    pub fn begin(&mut self, width: f32, height: f32) {
        self.verts.clear();
        self.width = width;
        self.height = height;
    }

    #[inline]
    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, color: [f32; 4]) {
        let a = HudVertex { pos: [x, y], uv: [u0, v0], color };
        let b = HudVertex { pos: [x + w, y], uv: [u1, v0], color };
        let c = HudVertex { pos: [x + w, y + h], uv: [u1, v1], color };
        let d = HudVertex { pos: [x, y + h], uv: [u0, v1], color };
        self.verts.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Colored rectangle (uses the solid white atlas tile).
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let s = solid_uv();
        self.quad(x, y, w, h, s[0], s[1], s[0], s[1], color);
    }

    /// Frame (four thin rectangles).
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, color: [f32; 4]) {
        self.rect(x, y, w, t, color);
        self.rect(x, y + h - t, w, t, color);
        self.rect(x, y + t, t, h - 2.0 * t, color);
        self.rect(x + w - t, y + t, t, h - 2.0 * t, color);
    }

    /// Full block tile (16x16 px) from the atlas.
    pub fn tile(&mut self, x: f32, y: f32, w: f32, h: f32, tile: u8, color: [f32; 4]) {
        let col = (tile as f32) % 16.0;
        let row = (tile as f32 / 16.0).floor();
        let e = 0.0005;
        self.quad(
            x, y, w, h,
            (col) / 16.0 + e, (row) / 16.0 + e,
            (col + 1.0) / 16.0 - e, (row + 1.0) / 16.0 - e,
            color,
        );
    }

    pub fn text_width(s: &str, scale: f32) -> f32 {
        s.chars().count() as f32 * 6.0 * scale
    }

    pub fn text(&mut self, x: f32, y: f32, s: &str, scale: f32, color: [f32; 4]) {
        let s_uv = solid_uv();
        let mut cx = x;
        for ch in s.chars() {
            if ch != ' ' {
                let g = glyph(ch);
                for (row, bits) in g.iter().enumerate() {
                    for col in 0..5 {
                        if (bits >> (4 - col)) & 1 == 1 {
                            let px = cx + col as f32 * scale;
                            let py = y + row as f32 * scale;
                            self.quad(px, py, scale, scale, s_uv[0], s_uv[1], s_uv[0], s_uv[1], color);
                        }
                    }
                }
            }
            cx += 6.0 * scale;
        }
    }

    pub fn text_shadow(&mut self, x: f32, y: f32, s: &str, scale: f32, color: [f32; 4]) {
        let sh = [0.0, 0.0, 0.0, color[3] * 0.75];
        self.text(x + scale, y + scale, s, scale, sh);
        self.text(x, y, s, scale, color);
    }

    pub fn text_centered(&mut self, cx: f32, y: f32, s: &str, scale: f32, color: [f32; 4]) {
        let w = Self::text_width(s, scale) - scale;
        self.text_shadow(cx - w * 0.5, y, s, scale, color);
    }

    pub fn heart(&mut self, x: f32, y: f32, px: f32, fill: f32) {
        const HEART: [&str; 8] = [
            ".XX...XX.",
            "XXXX.XXXX",
            "XXXXXXXXX",
            "XXXXXXXXX",
            ".XXXXXXX.",
            "..XXXXX..",
            "...XXX...",
            "....X....",
        ];
        let filled_cols = (fill.clamp(0.0, 1.0) * 9.0).round() as i32;
        let dark = rgba(0.12, 0.08, 0.08, 0.85);
        let red = rgba(0.86, 0.15, 0.17, 1.0);
        let bright = rgba(1.0, 0.45, 0.45, 1.0);
        for (row, line) in HEART.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch != 'X' {
                    continue;
                }
                let is_filled = (col as i32) < filled_cols;
                let c = if is_filled {
                    if (row == 1 && (col == 1 || col == 2)) || (row == 2 && col == 1) { bright } else { red }
                } else {
                    dark
                };
                self.rect(x + col as f32 * px, y + row as f32 * px, px, px, c);
            }
        }
    }

    /// Hunger shank icon: 9x8 pixel art, `fill` 0..1 fills it from the left.
    pub fn food(&mut self, x: f32, y: f32, px: f32, fill: f32) {
        const SHANK: [&str; 8] = [
            "..XXXXXX.",
            ".XXXXXXXX",
            ".XXXXXXXX",
            ".XXXXXXX.",
            "..XXXXX..",
            "...XX....",
            "..XX.....",
            ".XX......",
        ];
        let filled_cols = (fill.clamp(0.0, 1.0) * 9.0).round() as i32;
        let dark = rgba(0.12, 0.08, 0.08, 0.85);
        let meat = rgba(0.74, 0.42, 0.20, 1.0);
        let bone = rgba(0.93, 0.89, 0.80, 1.0);
        for (row, line) in SHANK.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch != 'X' {
                    continue;
                }
                let is_bone = row >= 5 && col <= 3;
                let is_filled = (col as i32) < filled_cols;
                let c = if is_filled {
                    if is_bone { bone } else { meat }
                } else {
                    dark
                };
                self.rect(x + col as f32 * px, y + row as f32 * px, px, px, c);
            }
        }
    }

    #[allow(dead_code)]
    pub fn white() -> [f32; 4] {
        rgba(1.0, 1.0, 1.0, 1.0)
    }
    #[allow(dead_code)]
    pub fn tile_px() -> f32 {
        TILE as f32
    }
}
