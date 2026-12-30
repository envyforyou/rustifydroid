//! Scanline renderer for software adapters. Reuse the same draw list and
//! glyph atlas, then upload one finished frame instead of running DX12 shaders.
use crate::{
    context::Context,
    paint::{Cmd, LEANING, MaskInst, SOFT_IMAGE, ShapeInst},
    text::SPRITE_ATLAS_SIZE,
};
use std::collections::HashMap;

#[derive(Default)]
struct Texture {
    w: usize,
    h: usize,
    data: Vec<u8>,
}
#[derive(Default)]
pub(crate) struct Raster {
    glyph: Texture,
    sprite: Texture,
    images: HashMap<u32, Texture>,
    background: Option<(u32, usize, usize, ShapeInst, Vec<u8>)>,
    frame: Vec<u8>,
}
impl Raster {
    /// Gives back what is as large as the window until the next frame.
    pub fn rest(&mut self) {
        self.frame = Vec::new();
        self.background = None
    }
    pub fn upload(&mut self, ctx: &mut Context) {
        for u in ctx.uploads.drain(..) {
            self.images.insert(
                u.id.0,
                Texture {
                    w: u.w as usize,
                    h: u.h as usize,
                    data: u.rgba,
                },
            );
        }
        for id in ctx.removed_images.drain(..) {
            self.images.remove(&id.0);
            if self.background.as_ref().is_some_and(|c| c.0 == id.0) {
                self.background = None
            }
        }
        let text = &mut ctx.text;
        text.atlas_reset = false;
        for u in text.uploads.drain(..) {
            let (t, n, b) = if u.color {
                (&mut self.sprite, SPRITE_ATLAS_SIZE as usize, 4)
            } else {
                (&mut self.glyph, text.atlas_size as usize, 1)
            };
            if t.w != n {
                let mut data = vec![0; n * n * b];
                for y in 0..t.h.min(n) {
                    let len = t.w.min(n) * b;
                    data[y * n * b..y * n * b + len]
                        .copy_from_slice(&t.data[y * t.w * b..y * t.w * b + len]);
                }
                *t = Texture { w: n, h: n, data };
            }
            for (row, src) in u.data.chunks_exact(u.w as usize * b).enumerate() {
                let at = ((u.y as usize + row) * n + u.x as usize) * b;
                t.data[at..at + src.len()].copy_from_slice(src);
            }
        }
    }
    pub fn draw(&mut self, ctx: &Context, w: usize, h: usize) -> &[u8] {
        let d = &ctx.paint.data;
        self.frame.resize(w * h * 4, 0);
        let mut first = true;
        let mut first_cmd = true;
        for cmd in &d.cmds {
            let Cmd::Shapes { start, end, image } = *cmd else {
                continue;
            };
            let shapes = &d.shapes[start as usize..end as usize];
            // Background fills and gradients are often stacked in one command.
            // Keep only the last opaque full-window one, since it covers all
            // the pixels the earlier ones painted.
            let begin = if first && first_cmd {
                shapes
                    .iter()
                    .rposition(|s| full_window_opaque(s, w, h))
                    .unwrap_or(0)
            } else {
                0
            };
            first_cmd = false;
            for s in &shapes[begin..] {
                let texture = match s.kind {
                    1 => Some(&self.glyph),
                    2 => Some(&self.sprite),
                    3 | LEANING | SOFT_IMAGE => self.images.get(&image.0),
                    _ => None,
                };
                if first {
                    first = false;
                    // A flat opaque background covers every pixel. Fill it directly
                    // instead of running the per-pixel rounded-rect path over the
                    // whole window.
                    if full_window_opaque(s, w, h) {
                        if s.color == s.color2 {
                            fill(&mut self.frame, bgra(s.color));
                        } else {
                            paint(&mut self.frame, w, h, s, &d.masks, texture);
                        }
                        continue;
                    }
                    // The wallpaper is opaque and static between theme changes.
                    if s.kind == 3
                        && s.mask == 0
                        && s.color[3] == 1.
                        && s.radius[0] <= 0.02
                        && s.radius[1] <= 0.02
                        && s.rect[0] <= 0.
                        && s.rect[1] <= 0.
                        && s.rect[2] >= w as f32
                        && s.rect[3] >= h as f32
                        && s.clip[0] <= 0.
                        && s.clip[1] <= 0.
                        && s.clip[2] >= w as f32
                        && s.clip[3] >= h as f32
                    {
                        if let Some((id, cw, ch, prev, px)) = &self.background
                            && (*id, *cw, *ch) == (image.0, w, h)
                            && bytemuck::bytes_of(prev) == bytemuck::bytes_of(s)
                        {
                            self.frame.copy_from_slice(px);
                        } else {
                            paint(&mut self.frame, w, h, s, &d.masks, texture);
                            self.background = Some((image.0, w, h, *s, self.frame.clone()));
                        }
                        continue;
                    }
                    fill(&mut self.frame, bgra(d.clear));
                }
                paint(&mut self.frame, w, h, s, &d.masks, texture);
            }
        }
        &self.frame
    }
}
/// Whether a shape paints an opaque rectangle over the whole window with no
/// edge effects, so nothing behind it shows through.
fn full_window_opaque(s: &ShapeInst, w: usize, h: usize) -> bool {
    s.kind == 0
        && s.mask == 0
        && s.turn == 0.0
        && s.stroke == 0.0
        && s.soft == 0.0
        && s.color[3] == 1.0
        && s.color2[3] == 1.0
        && s.radius[0] >= 0.0
        && s.radius[1] >= 0.0
        && s.radius[0] <= 0.02
        && s.radius[1] <= 0.02
        && s.rect[0] <= 0.
        && s.rect[1] <= 0.
        && s.rect[2] >= w as f32
        && s.rect[3] >= h as f32
        && s.clip[0] <= 0.
        && s.clip[1] <= 0.
        && s.clip[2] >= w as f32
        && s.clip[3] >= h as f32
}
fn bgra(c: [f32; 4]) -> [u8; 4] {
    [
        (255. * c[2]) as u8,
        (255. * c[1]) as u8,
        (255. * c[0]) as u8,
        255,
    ]
}
fn fill(dst: &mut [u8], color: [u8; 4]) {
    for p in dst.chunks_exact_mut(4) {
        p.copy_from_slice(&color);
    }
}
/// Converts one row of raster BGRA pixels into Android RGBA bytes.
#[cfg(any(target_os = "android", test))]
#[inline]
fn swizzle_bgra_row(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = 255;
    }
}
/// Converts one scaled row of raster BGRA pixels into Android RGBA bytes.
#[cfg(any(target_os = "android", test))]
#[inline]
fn swizzle_bgra_scaled_row(src: &[u8], dst: &mut [u8], xs: &[usize]) {
    for (d, &sx) in dst.chunks_exact_mut(4).zip(xs) {
        let s = &src[sx * 4..sx * 4 + 4];
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = 255;
    }
}
/// Converts one row of raster BGRA pixels into Android RGB565 bytes.
#[cfg(any(target_os = "android", test))]
#[inline]
fn pack_bgr565_row(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(2)) {
        let r = (u16::from(s[2]) >> 3) << 11;
        let g = (u16::from(s[1]) >> 2) << 5;
        let b = u16::from(s[0]) >> 3;
        d.copy_from_slice(&(r | g | b).to_ne_bytes());
    }
}
/// Converts one scaled row of raster BGRA pixels into Android RGB565 bytes.
#[cfg(any(target_os = "android", test))]
#[inline]
fn pack_bgr565_scaled_row(src: &[u8], dst: &mut [u8], xs: &[usize]) {
    for (d, &sx) in dst.chunks_exact_mut(2).zip(xs) {
        let s = &src[sx * 4..sx * 4 + 4];
        let r = (u16::from(s[2]) >> 3) << 11;
        let g = (u16::from(s[1]) >> 2) << 5;
        let b = u16::from(s[0]) >> 3;
        d.copy_from_slice(&(r | g | b).to_ne_bytes());
    }
}
fn edge(d: f32) -> f32 {
    (0.5 - d).clamp(0., 1.)
}
fn distance(r: [f32; 4], radius: [f32; 2], x: f32, y: f32) -> f32 {
    let dx = (r[0] - x).max(x - r[2]);
    let dy = (r[1] - y).max(y - r[3]);
    let a = dx + radius[0];
    let b = dy + radius[1];
    if a <= 0. || b <= 0. || radius[0] * radius[1] == 0. {
        return dx.max(dy);
    }
    let rx = a / radius[0];
    let ry = b / radius[1];
    ((rx * rx + ry * ry).sqrt() - 1.) * radius[0].min(radius[1])
}
fn mask_alpha(mut id: u32, masks: &[MaskInst], x: f32, y: f32) -> f32 {
    let mut alpha = 1.;
    while id != 0 && alpha > 0. {
        let m = &masks[id as usize - 1];
        let d = distance(m.rect, m.radius, x, y);
        let a = if m.soft > 0. {
            let t = (-d / m.soft).clamp(0., 1.);
            t * t * (3. - 2. * t)
        } else {
            edge(d)
        };
        alpha *= if m.invert > 0.5 { 1. - a } else { a };
        for (f, d) in
            m.feather
                .into_iter()
                .zip([x - m.rect[0], y - m.rect[1], m.rect[2] - x, m.rect[3] - y])
        {
            if f > 0. {
                let t = (d / f).clamp(0., 1.);
                alpha *= t * t * (3. - 2. * t);
            }
        }
        id = m.parent;
    }
    alpha
}
fn paint(
    dst: &mut [u8],
    w: usize,
    h: usize,
    s: &ShapeInst,
    masks: &[MaskInst],
    texture: Option<&Texture>,
) {
    if s.kind == 0
        && s.turn == 0.0
        && s.mask == 0
        && s.soft == 0.0
        && s.stroke == 0.0
        && s.color == s.color2
        && s.color[3] > 0.0
        && s.rect[0] <= s.rect[2]
        && s.rect[1] <= s.rect[3]
        && s.radius[0] >= 0.0
        && s.radius[1] >= 0.0
    {
        paint_solid_rect(dst, w, h, s);
        return;
    }
    if s.kind == 1
        && s.turn == 0.0
        && s.mask == 0
        && s.soft == 0.0
        && s.stroke == 0.0
        && s.color == s.color2
        && s.color[3] > 0.0
        && s.rect[0] < s.rect[2]
        && s.rect[1] < s.rect[3]
        && let Some(tex) = texture
    {
        paint_glyph(dst, w, h, s, tex);
        return;
    }
    if s.kind == 0
        && s.turn == 0.0
        && s.mask == 0
        && s.soft == 0.0
        && s.stroke == 0.0
        && s.color != s.color2
        && s.rect[0] <= s.rect[2]
        && s.rect[1] <= s.rect[3]
        && s.radius[0] >= 0.0
        && s.radius[1] >= 0.0
    {
        paint_gradient_rect(dst, w, h, s);
        return;
    }
    paint_generic(dst, w, h, s, masks, texture);
}

#[inline]
fn gradient_color(s: &ShapeInst, base: [u8; 4], mix: f32) -> ([u8; 4], f32) {
    if mix > 0. && s.color != s.color2 {
        let m = std::array::from_fn(|k| s.color[k] + mix * (s.color2[k] - s.color[k]));
        (bgra(m), m[3])
    } else {
        (base, s.color[3])
    }
}

#[inline]
fn blend_gradient_pixel(p: &mut [u8], c: [u8; 4], a: f32) {
    if a >= 0.999 {
        p.copy_from_slice(&c);
    } else {
        let alpha = (a * 256.) as u32;
        for k in 0..3 {
            p[k] = ((p[k] as u32 * (256 - alpha) + c[k] as u32 * alpha + 128) >> 8) as u8;
        }
        p[3] = 255;
    }
}

#[inline]
fn shade_gradient_pixel(
    s: &ShapeInst,
    base: [u8; 4],
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    p: &mut [u8],
) {
    let edge = edge(distance(s.rect, s.radius, x, y));
    if edge <= 0. {
        return;
    }
    let mix = (u * s.uv[0] + v * s.uv[1]).clamp(0., 1.);
    let (c, a) = gradient_color(s, base, mix);
    blend_gradient_pixel(p, c, a * edge);
}

/// Fast path for axis-aligned linear gradients: fills the fully covered
/// interior without per-pixel distance work and fills vertical gradients one
/// row at a time.
fn paint_gradient_rect(dst: &mut [u8], w: usize, h: usize, s: &ShapeInst) {
    let [l, t, r, b] = s.rect;
    let [cl, ct, cr, cb] = s.clip;
    let from = |edge: f32, clip: f32| (edge - 1.).floor().max((clip - 0.5).ceil()) as usize;
    let to = |edge: f32, clip: f32| (edge + 1.).ceil().min((clip + 0.5).floor()) as usize;
    let (x0, x1) = (from(l, cl), to(r, cr).min(w));
    let (y0, y1) = (from(t, ct), to(b, cb).min(h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let base = bgra(s.color);
    let iw = 1. / (r - l).max(0.001);
    let ih = 1. / (b - t).max(0.001);
    let mx = s.radius[0].max(0.) + 0.5;
    let my = s.radius[1].max(0.) + 0.5;
    let full_x = full_range(l + mx, r - mx, w, x0, x1);
    let full_y = full_range(t + my, b - my, h, y0, y1);
    let vertical = s.uv[0] == 0.0;
    for j in y0..y1 {
        let y = j as f32 + 0.5;
        let v = (y - t) * ih;
        let row = &mut dst[(j * w + x0) * 4..(j * w + x1) * 4];
        let full_row = full_y.is_some_and(|(fy0, fy1)| j >= fy0 && j < fy1);
        if full_row && let Some((fx0, fx1)) = full_x {
            let left = (fx0 - x0) * 4;
            let right = (fx1 - x0) * 4;
            for (p, i) in row[..left].chunks_exact_mut(4).zip(x0..fx0) {
                let x = i as f32 + 0.5;
                let u = (x - l) * iw;
                shade_gradient_pixel(s, base, x, y, u, v, p);
            }
            let mid = &mut row[left..right];
            if vertical {
                let mix = (v * s.uv[1]).clamp(0., 1.);
                let (c, a) = gradient_color(s, base, mix);
                if a >= 0.999 {
                    for p in mid.chunks_exact_mut(4) {
                        p.copy_from_slice(&c);
                    }
                } else {
                    let alpha = (a * 256.) as u32;
                    if alpha == 0 {
                        for p in mid.chunks_exact_mut(4) {
                            p[3] = 255;
                        }
                    } else {
                        for p in mid.chunks_exact_mut(4) {
                            for k in 0..3 {
                                p[k] = ((p[k] as u32 * (256 - alpha)
                                    + c[k] as u32 * alpha
                                    + 128)
                                    >> 8) as u8;
                            }
                            p[3] = 255;
                        }
                    }
                }
            } else {
                for (p, i) in mid.chunks_exact_mut(4).zip(fx0..fx1) {
                    let x = i as f32 + 0.5;
                    let u = (x - l) * iw;
                    shade_gradient_pixel(s, base, x, y, u, v, p);
                }
            }
            for (p, i) in row[right..].chunks_exact_mut(4).zip(fx1..x1) {
                let x = i as f32 + 0.5;
                let u = (x - l) * iw;
                shade_gradient_pixel(s, base, x, y, u, v, p);
            }
        } else {
            for (p, i) in row.chunks_exact_mut(4).zip(x0..x1) {
                let x = i as f32 + 0.5;
                let u = (x - l) * iw;
                shade_gradient_pixel(s, base, x, y, u, v, p);
            }
        }
    }
}

/// Fast path for axis-aligned text glyphs: samples the glyph atlas alpha
/// directly without the per-pixel rounded-rect, rotation and gradient work.
fn paint_glyph(dst: &mut [u8], w: usize, h: usize, s: &ShapeInst, tex: &Texture) {
    if tex.w == 0 || tex.h == 0 {
        return;
    }
    let [l, t, r, b] = s.rect;
    let [cl, ct, cr, cb] = s.clip;
    let from = |edge: f32, clip: f32| (edge - 1.).floor().max((clip - 0.5).ceil()) as usize;
    let to = |edge: f32, clip: f32| (edge + 1.).ceil().min((clip + 0.5).floor()) as usize;
    let (x0, x1) = (from(l, cl), to(r, cr).min(w));
    let (y0, y1) = (from(t, ct), to(b, cb).min(h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let base = bgra(s.color);
    let ca = s.color[3];
    let iw = 1. / (r - l).max(0.001);
    let ih = 1. / (b - t).max(0.001);
    let (du, dv) = (s.uv[2] - s.uv[0], s.uv[3] - s.uv[1]);
    let (tw, th) = (tex.w as f32, tex.h as f32);
    let (max_tx, max_ty) = (tex.w - 1, tex.h - 1);
    for j in y0..y1 {
        let y = j as f32 + 0.5;
        let v = (y - t) * ih;
        if !(0. ..1.).contains(&v) {
            continue;
        }
        let ty = (((s.uv[1] + v * dv) * th) as usize).min(max_ty);
        let row_base = ty * tex.w;
        let row = &mut dst[(j * w + x0) * 4..(j * w + x1) * 4];
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            let x = (x0 + i) as f32 + 0.5;
            let u = (x - l) * iw;
            if !(0. ..1.).contains(&u) {
                continue;
            }
            let tx = (((s.uv[0] + u * du) * tw) as usize).min(max_tx);
            let a = tex.data[row_base + tx] as f32 / 255. * ca;
            if a <= 0. {
                continue;
            }
            if a >= 0.999 {
                p.copy_from_slice(&base);
            } else {
                let alpha = (a * 256.) as u32;
                for k in 0..3 {
                    p[k] = ((p[k] as u32 * (256 - alpha) + base[k] as u32 * alpha + 128) >> 8)
                        as u8;
                }
                p[3] = 255;
            }
        }
    }
}

/// Fully covered pixel range for an axis-aligned rounded rectangle: pixel
/// centres inside `[lo, hi]` on an axis with radius margin. Returns an
/// exclusive end, clipped to `[clip0, clip1)`.
fn full_range(
    lo: f32,
    hi: f32,
    bound: usize,
    clip0: usize,
    clip1: usize,
) -> Option<(usize, usize)> {
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return None;
    }
    let start = ((lo - 0.5).ceil().max(0.0) as usize).max(clip0);
    let end = (((hi - 0.5).floor() + 1.0).max(0.0) as usize)
        .min(bound)
        .min(clip1);
    (start < end).then_some((start, end))
}

#[inline]
fn shade_solid_rect_pixel(
    s: &ShapeInst,
    base: [u8; 4],
    ca: f32,
    x: f32,
    y: f32,
    p: &mut [u8],
) {
    let d = distance(s.rect, s.radius, x, y);
    let a = edge(d) * ca;
    if a <= 0.0 {
        return;
    }
    if a >= 0.999 {
        p.copy_from_slice(&base);
    } else {
        let alpha = (a * 256.) as u32;
        for k in 0..3 {
            p[k] = ((p[k] as u32 * (256 - alpha) + base[k] as u32 * alpha + 128) >> 8) as u8;
        }
        p[3] = 255;
    }
}

/// Fast path for solid, axis-aligned, unmasked and unstroked rounded
/// rectangles: fill the fully covered interior span directly and run the
/// anti-aliased edge only where it is needed.
fn paint_solid_rect(dst: &mut [u8], w: usize, h: usize, s: &ShapeInst) {
    let [l, t, r, b] = s.rect;
    let [cl, ct, cr, cb] = s.clip;
    let from = |edge: f32, clip: f32| (edge - 1.).floor().max((clip - 0.5).ceil()) as usize;
    let to = |edge: f32, clip: f32| (edge + 1.).ceil().min((clip + 0.5).floor()) as usize;
    let (x0, x1) = (from(l, cl), to(r, cr).min(w));
    let (y0, y1) = (from(t, ct), to(b, cb).min(h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let base = bgra(s.color);
    let ca = s.color[3];
    let mx = s.radius[0].max(0.5);
    let my = s.radius[1].max(0.5);
    let full_x = full_range(l + mx, r - mx, w, x0, x1);
    let full_y = full_range(t + my, b - my, h, y0, y1);
    for j in y0..y1 {
        let y = j as f32 + 0.5;
        let row = &mut dst[(j * w + x0) * 4..(j * w + x1) * 4];
        let full_row = full_y.is_some_and(|(fy0, fy1)| j >= fy0 && j < fy1);
        if full_row && let Some((fx0, fx1)) = full_x {
            let left = (fx0 - x0) * 4;
            let right = (fx1 - x0) * 4;
            for (p, i) in row[..left].chunks_exact_mut(4).zip(x0..fx0) {
                shade_solid_rect_pixel(s, base, ca, i as f32 + 0.5, y, p);
            }
            let mid = &mut row[left..right];
            if ca >= 0.999 {
                for p in mid.chunks_exact_mut(4) {
                    p.copy_from_slice(&base);
                }
            } else {
                let alpha = (ca * 256.) as u32;
                for p in mid.chunks_exact_mut(4) {
                    for k in 0..3 {
                        p[k] = ((p[k] as u32 * (256 - alpha) + base[k] as u32 * alpha + 128)
                            >> 8) as u8;
                    }
                    p[3] = 255;
                }
            }
            for (p, i) in row[right..].chunks_exact_mut(4).zip(fx1..x1) {
                shade_solid_rect_pixel(s, base, ca, i as f32 + 0.5, y, p);
            }
        } else {
            for (p, i) in row.chunks_exact_mut(4).zip(x0..x1) {
                shade_solid_rect_pixel(s, base, ca, i as f32 + 0.5, y, p);
            }
        }
    }
}

fn paint_generic(
    dst: &mut [u8],
    w: usize,
    h: usize,
    s: &ShapeInst,
    masks: &[MaskInst],
    texture: Option<&Texture>,
) {
    let [l, t, r, b] = s.rect;
    let [cl, ct, cr, cb] = s.clip;
    let pad = 1. + 2.5 * s.soft + if s.kind == 5 { s.stroke } else { 0. };
    let pad = if s.turn != 0. {
        pad * 1.5 + 0.5 * (r - l).max(b - t)
    } else {
        pad
    };
    let (sin, cos) = s.turn.sin_cos();
    // A clip cuts at the middle of a pixel, as in common.wgsl.
    let from = |edge: f32, clip: f32| (edge - pad).floor().max((clip - 0.5).ceil()) as usize;
    let to = |edge: f32, clip: f32| (edge + pad).ceil().min((clip + 0.5).floor()) as usize;
    let (x0, x1) = (from(l.min(r), cl), to(l.max(r), cr).min(w));
    let (y0, y1) = (from(t.min(b), ct), to(t.max(b), cb).min(h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let dx = r - l;
    let dy = b - t;
    let iw = 1. / dx.max(0.001);
    let ih = 1. / dy.max(0.001);
    let base = bgra(s.color);
    for j in y0..y1 {
        let y = j as f32 + 0.5;
        let v = (y - t) * ih;
        let row = &mut dst[(j * w + x0) * 4..(j * w + x1) * 4];
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            let x = (x0 + i) as f32 + 0.5;
            // The masks are not turned with it.
            let at = (x, y);
            let (x, y, v) = if s.turn != 0. {
                let (dx, dy) = (x - (l + r) * 0.5, y - (t + b) * 0.5);
                let y = (t + b) * 0.5 - dx * sin + dy * cos;
                ((l + r) * 0.5 + dx * cos + dy * sin, y, (y - t) * ih)
            } else {
                (x, y, v)
            };
            let u = (x - l) * iw;
            let mut a = 1.0;
            let mut c = base;
            let mut mix = 0.;
            match s.kind {
                // One that leans lies flat here, without its light.
                1..=3 | LEANING | SOFT_IMAGE => {
                    let Some(tex) = texture else { continue };
                    if u < 0. || v < 0. || u >= 1. || v >= 1. || tex.w == 0 || tex.h == 0 {
                        continue;
                    }
                    let tx = ((s.uv[0] + u * (s.uv[2] - s.uv[0])) * tex.w as f32) as usize;
                    let ty = ((s.uv[1] + v * (s.uv[3] - s.uv[1])) * tex.h as f32) as usize;
                    let k = ty.min(tex.h - 1) * tex.w + tx.min(tex.w - 1);
                    if s.kind == 1 {
                        a *= tex.data[k] as f32 / 255.;
                        // The edge of what was sung, as in shape.wgsl.
                        if s.radius[1] > 0. {
                            let f = (0.5 + (s.radius[0] - x) / (2. * s.radius[1])).clamp(0., 1.);
                            mix = f * f * (3. - 2. * f);
                        }
                    } else if s.kind == SOFT_IMAGE {
                        let src = &tex.data[k * 4..k * 4 + 4];
                        let mut rgb = [
                            src[0] as f32 / 255.,
                            src[1] as f32 / 255.,
                            src[2] as f32 / 255.,
                        ];
                        let py = y - t;
                        if s.radius[0] > 0. && py < s.radius[0] {
                            let sa = s.radius[1] * (1. - (py / s.radius[0]).clamp(0., 1.));
                            for ch in &mut rgb {
                                *ch *= 1. - sa;
                            }
                        }
                        if s.power < 1. {
                            let gt = ((v - s.power) / (1. - s.power).max(0.001)).clamp(0., 1.);
                            for ch in 0..3 {
                                rgb[ch] += (s.color[ch] - rgb[ch]) * gt;
                            }
                        }
                        if s.color2[3] > 0. {
                            for ch in 0..3 {
                                rgb[ch] += (s.color[ch] - rgb[ch]) * s.color2[3];
                            }
                        }
                        c = [
                            (rgb[2] * 255. + 0.5) as u8,
                            (rgb[1] * 255. + 0.5) as u8,
                            (rgb[0] * 255. + 0.5) as u8,
                            255,
                        ];
                        a *= src[3] as f32 / 255.;
                    } else {
                        let src = &tex.data[k * 4..k * 4 + 4];
                        c = [src[2], src[1], src[0], 255];
                        // Images take a tint, emoji keep their colors.
                        if s.kind == 3 && s.color[..3] != [1.; 3] {
                            for k in 0..3 {
                                c[k] = (c[k] as f32 * s.color[2 - k] + 0.5) as u8;
                            }
                        }
                        a *= src[3] as f32 / 255.;
                        if s.kind == 3 && s.radius != [0.; 2] {
                            a *= edge(distance(s.rect, s.radius, x, y));
                        }
                    }
                }
                4 => {
                    let q = x - l - dx * 0.5;
                    let z = y - t - dy * 0.5;
                    let rr = dx.min(dy) * 0.5 - s.stroke;
                    let angle = (z.atan2(q) - s.radius[0]).rem_euclid(std::f32::consts::TAU);
                    let end = s.radius[1];
                    let d = if angle <= end {
                        mix = angle / end.max(0.0001);
                        ((q * q + z * z).sqrt() - rr).abs()
                    } else {
                        mix = if angle - end < std::f32::consts::TAU - angle {
                            1.
                        } else {
                            0.
                        };
                        let (sin, cos) = (s.radius[0] + mix * end).sin_cos();
                        ((q - cos * rr).powi(2) + (z - sin * rr).powi(2)).sqrt()
                    };
                    a *= edge(d - s.stroke);
                }
                5 => {
                    let f = (((x - l) * dx + (y - t) * dy) / (dx * dx + dy * dy).max(0.0001))
                        .clamp(0., 1.);
                    a *= edge(
                        ((x - l - dx * f).powi(2) + (y - t - dy * f).powi(2)).sqrt() - s.stroke,
                    );
                }
                _ => {
                    let d = distance(s.rect, s.radius, x, y);
                    a *= if s.stroke > 0. {
                        edge((d + s.stroke * 0.5).abs() - s.stroke * 0.5)
                    } else if s.soft > 0. {
                        1. / (1. + (d / (s.soft * 0.42)).exp())
                    } else {
                        edge(d)
                    };
                    mix = (u * s.uv[0] + v * s.uv[1]).clamp(0., 1.);
                }
            }
            if a <= 0. {
                continue;
            }
            if mix > 0. && s.color != s.color2 {
                let m = std::array::from_fn(|k| s.color[k] + mix * (s.color2[k] - s.color[k]));
                c = bgra(m);
                a *= m[3];
            } else {
                a *= s.color[3];
            }
            if s.mask != 0 {
                a *= mask_alpha(s.mask, masks, at.0, at.1);
            }
            if a >= 0.999 {
                p.copy_from_slice(&c)
            } else {
                let alpha = (a * 256.) as u32;
                for k in 0..3 {
                    p[k] = ((p[k] as u32 * (256 - alpha) + c[k] as u32 * alpha + 128) >> 8) as u8;
                }
                p[3] = 255;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    /// Paints `s` on black and returns the rows of the picture in BGRA.
    fn painted(w: usize, h: usize, s: ShapeInst, texture: Option<&Texture>) -> Vec<Vec<[u8; 4]>> {
        let mut px = vec![0; w * h * 4];
        paint(&mut px, w, h, &s, &[], texture);
        let row = |r: &[u8]| {
            r.chunks_exact(4)
                .map(|p| [p[0], p[1], p[2], p[3]])
                .collect()
        };
        px.chunks_exact(w * 4).map(row).collect()
    }

    fn shape(kind: u32, rect: [f32; 4]) -> ShapeInst {
        let (uv, clip) = ([0., 0., 1., 1.], [-1e6, -1e6, 1e6, 1e6]);
        ShapeInst {
            rect,
            uv,
            clip,
            kind,
            color: [1.; 4],
            color2: [1.; 4],
            ..Zeroable::zeroed()
        }
    }

    #[test]
    fn a_lit_glyph_changes_color_from_left_to_right() {
        let mut s = shape(1, [0., 0., 8., 8.]);
        (s.color, s.color2, s.radius) = ([0., 0., 1., 1.], [1., 0., 0., 1.], [4., 1.]);
        let glyph = Texture {
            w: 1,
            h: 1,
            data: vec![255],
        };
        let rows = painted(8, 8, s, Some(&glyph));
        assert!(rows.iter().all(|r| *r == rows[0]), "the same in every row");
        assert_eq!(
            (rows[0][0], rows[0][7]),
            ([0, 0, 255, 255], [255, 0, 0, 255])
        );
    }

    #[test]
    fn an_image_takes_a_tint_and_an_emoji_does_not() {
        let white = Texture {
            w: 1,
            h: 1,
            data: vec![255; 4],
        };
        for (kind, want) in [(3, [0, 0, 255, 255]), (2, [255; 4])] {
            let s = ShapeInst {
                color: [1., 0., 0., 1.],
                color2: [1., 0., 0., 1.],
                ..shape(kind, [0., 0., 4., 4.])
            };
            assert_eq!(painted(4, 4, s, Some(&white))[1][1], want);
        }
    }

    #[test]
    fn a_clip_between_pixels_cuts_at_their_middle() {
        let s = |clip| ShapeInst {
            clip,
            ..shape(0, [0., 0., 20., 20.])
        };
        let lit = |clip: [f32; 4]| {
            let rows = painted(20, 20, s(clip), None);
            let on = |p: &[u8; 4]| p[0] > 0;
            let (xs, ys) = (&rows[8], rows.iter().map(|r| r[8]).collect::<Vec<_>>());
            [
                xs.iter().position(on),
                xs.iter().rposition(on),
                ys.iter().position(on),
                ys.iter().rposition(on),
            ]
            .map(Option::unwrap)
        };
        assert_eq!(lit([4.8, 5.2, 15.2, 14.8]), [5, 14, 5, 14]);
        assert_eq!(lit([4.5, 5.5, 14.5, 15.4]), [4, 14, 5, 14]);
        assert_eq!(lit([0., 0., 20., 20.]), [0, 19, 0, 19]);
    }

    #[test]
    fn a_picture_that_leans_lies_flat() {
        let red = Texture {
            w: 1,
            h: 1,
            data: vec![255, 0, 0, 255],
        };
        let mut s: ShapeInst = bytemuck::Zeroable::zeroed();
        (s.rect, s.clip, s.uv) = ([0., 0., 4., 4.], [0., 0., 4., 4.], [0., 0., 1., 1.]);
        (s.color, s.color2, s.kind) = ([1.; 4], [0.1, 0.1, 1000., 0.3], LEANING);
        let mut pixels = vec![0; 4 * 4 * 4];
        paint(&mut pixels, 4, 4, &s, &[], Some(&red));
        // Blue comes first here.
        assert!(
            pixels.chunks(4).all(|p| p == [0, 0, 255, 255]),
            "{pixels:?}"
        );
    }

    #[test]
    fn solid_rect_fast_path_matches_generic() {
        let cases = [
            ([2.5, 3.5, 40.2, 28.7], [0., 0.], [1., 1., 1., 1.]),
            ([0.3, 0.4, 31.7, 20.1], [7.5, 3.25], [0.2, 0.5, 0.9, 0.6]),
            ([-4., -2., 50., 40.], [12., 12.], [0.8, 0.1, 0.3, 0.35]),
            ([5.5, 5.5, 6.5, 6.5], [0., 0.], [1., 0., 0., 1.]),
        ];
        for (rect, radius, color) in cases {
            let s = ShapeInst {
                rect,
                radius,
                color,
                color2: color,
                clip: [-100., -100., 100., 100.],
                ..shape(0, rect)
            };
            let mut fast = vec![10u8; 60 * 50 * 4];
            let mut slow = fast.clone();
            paint(&mut fast, 60, 50, &s, &[], None);
            paint_generic(&mut slow, 60, 50, &s, &[], None);
            assert_eq!(fast, slow, "rect {rect:?} radius {radius:?} color {color:?}");
        }
    }

    #[test]
    fn glyph_fast_path_matches_generic() {
        let tex = Texture {
            w: 4,
            h: 4,
            data: vec![
                0, 64, 128, 255, 255, 200, 100, 0, 10, 20, 30, 40, 50, 60, 70, 80,
            ],
        };
        let cases = [
            ([2.3, 3.7, 8.2, 9.4], [0., 0., 1., 1.], [0.2, 0.4, 0.8, 1.], [-100., -100., 100., 100.]),
            ([1.5, 2.5, 7.5, 8.5], [0.25, 0.25, 0.75, 0.75], [1., 1., 1., 0.5], [2.2, 3.1, 6.8, 7.9]),
            ([-3., -2., 12., 10.], [0., 0., 1., 1.], [0.5, 0.2, 0.1, 0.75], [-100., -100., 100., 100.]),
        ];
        for (rect, uv, color, clip) in cases {
            let s = ShapeInst {
                rect,
                uv,
                color,
                color2: color,
                clip,
                ..shape(1, rect)
            };
            let mut fast = vec![30u8; 30 * 25 * 4];
            let mut slow = fast.clone();
            paint(&mut fast, 30, 25, &s, &[], Some(&tex));
            paint_generic(&mut slow, 30, 25, &s, &[], Some(&tex));
            assert_eq!(fast, slow, "rect {rect:?} uv {uv:?} color {color:?} clip {clip:?}");
        }
    }

    #[test]
    fn gradient_fast_path_matches_generic() {
        let cases = [
            ([0., 0., 60., 40.], [0., 0.], [0.2, 0.4, 0.8, 1.], [0.9, 0.1, 0.2, 1.], [0., 1.]),
            ([2.3, 3.7, 40.2, 28.7], [8., 8.], [1., 1., 1., 0.5], [0., 0., 0., 0.], [0.25, 1.]),
            ([0.3, 0.4, 31.7, 20.1], [7.5, 3.25], [0.8, 0.1, 0.3, 0.35], [0.1, 0.9, 0.4, 0.9], [1., 0.]),
            ([-4., -2., 50., 40.], [12., 12.], [0.5, 0.2, 0.1, 0.75], [0.2, 0.8, 0.9, 0.2], [0.6, 0.8]),
            ([5.5, 5.5, 6.5, 6.5], [0., 0.], [1., 0., 0., 1.], [0., 0., 1., 1.], [0., 1.]),
        ];
        for (rect, radius, c1, c2, dir) in cases {
            let s = ShapeInst {
                rect,
                radius,
                color: c1,
                color2: c2,
                uv: [dir[0], dir[1], 0., 0.],
                clip: [3.2, 2.1, 50.4, 35.7],
                ..shape(0, rect)
            };
            let mut fast = vec![10u8; 60 * 50 * 4];
            let mut slow = fast.clone();
            paint(&mut fast, 60, 50, &s, &[], None);
            paint_generic(&mut slow, 60, 50, &s, &[], None);
            assert_eq!(fast, slow, "rect {rect:?} radius {radius:?} c1 {c1:?} c2 {c2:?} dir {dir:?}");
        }
    }

    #[test]
    fn android_present_converts_bgra_rows() {
        let src = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut rgba = [0u8; 8];
        swizzle_bgra_row(&src, &mut rgba);
        assert_eq!(rgba, [3, 2, 1, 255, 7, 6, 5, 255]);

        let mut scaled = [0u8; 12];
        swizzle_bgra_scaled_row(&src, &mut scaled, &[0, 1, 0]);
        assert_eq!(scaled, [3, 2, 1, 255, 7, 6, 5, 255, 3, 2, 1, 255]);

        let mut rgb565 = [0u8; 4];
        pack_bgr565_row(&[0, 0, 255, 255, 255, 0, 0, 255], &mut rgb565);
        assert_eq!(
            [
                u16::from_ne_bytes([rgb565[0], rgb565[1]]),
                u16::from_ne_bytes([rgb565[2], rgb565[3]])
            ],
            [0xF800, 0x001F]
        );
        let mut scaled565 = [0u8; 4];
        pack_bgr565_scaled_row(&[0, 0, 255, 255, 255, 0, 0, 255], &mut scaled565, &[1, 0]);
        assert_eq!(
            [
                u16::from_ne_bytes([scaled565[0], scaled565[1]]),
                u16::from_ne_bytes([scaled565[2], scaled565[3]])
            ],
            [0x001F, 0xF800]
        );
    }

    #[test]
    fn a_soft_image_fades_into_its_tint() {
        let red = Texture {
            w: 1,
            h: 1,
            data: vec![255, 0, 0, 255],
        };
        let mut s: ShapeInst = bytemuck::Zeroable::zeroed();
        (s.rect, s.clip, s.uv) = ([0., 0., 4., 4.], [0., 0., 4., 4.], [0., 0., 1., 1.]);
        (s.color, s.color2, s.power, s.kind) =
            ([0., 0., 1., 1.], [0., 0., 1., 0.5], 1., SOFT_IMAGE);
        let rows = painted(4, 4, s, Some(&red));
        // Halfway between red (0,0,255) and blue tint (255,0,0) in BGRA.
        assert_eq!(rows[1][1], [128, 0, 128, 255]);
    }
}

#[cfg(windows)]
pub(crate) fn present(window: &winit::window::Window, pixels: &[u8], w: u32, h: u32) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn SetDIBitsToDevice(
            dc: isize,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            sx: i32,
            sy: i32,
            start: u32,
            lines: u32,
            bits: *const u8,
            info: *const u32,
            usage: u32,
        ) -> i32;
    }
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get();
    // BITMAPINFOHEADER: top-down BGRA, one plane, 32 bits per pixel, BI_RGB.
    let header = [40u32, w, h.wrapping_neg(), (32 << 16) | 1, 0, 0, 0, 0, 0, 0];
    assert_eq!(pixels.len(), w as usize * h as usize * 4);
    // SAFETY: the live window owns the handle. The 32-bit rows are DWORD-aligned
    // and both buffers remain alive until the synchronous transfer completes.
    unsafe {
        let dc = GetDC(hwnd);
        if dc != 0 {
            SetDIBitsToDevice(
                dc,
                0,
                0,
                w,
                h,
                0,
                0,
                0,
                h,
                pixels.as_ptr(),
                header.as_ptr(),
                0,
            );
            ReleaseDC(hwnd, dc);
        }
    }
}

#[cfg(target_os = "android")]
pub(crate) fn present_android(pixels: &[u8], w: u32, h: u32) {
    use ndk::hardware_buffer_format::HardwareBufferFormat;
    use std::{ffi::c_void, mem::MaybeUninit};

    let Some(window) = crate::android::android_app().and_then(|app| app.native_window()) else {
        return;
    };
    #[repr(C)]
    struct WindowBuffer {
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        bits: *mut c_void,
        reserved: [u32; 6],
    }
    #[link(name = "android")]
    unsafe extern "C" {
        fn ANativeWindow_lock(
            window: *mut c_void,
            buffer: *mut WindowBuffer,
            dirty_bounds: *const c_void,
        ) -> i32;
        fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
    }
    let mut buffer = MaybeUninit::<WindowBuffer>::uninit();
    // SAFETY: `window` keeps the native surface alive, and Android initializes `buffer` on success.
    if unsafe {
        ANativeWindow_lock(
            window.ptr().as_ptr().cast(),
            buffer.as_mut_ptr(),
            std::ptr::null(),
        )
    } != 0
    {
        return;
    }
    // SAFETY: the successful lock initialized the buffer and grants exclusive write access
    // until the matching unlock-and-post below.
    let buffer = unsafe { buffer.assume_init() };
    let (dst_w, dst_h) = (buffer.width.max(0) as usize, buffer.height.max(0) as usize);
    let format = HardwareBufferFormat::from(buffer.format);
    if dst_w == 0 || dst_h == 0 || w == 0 || h == 0 {
        // SAFETY: every successful lock must be paired with this call.
        unsafe { ANativeWindow_unlockAndPost(window.ptr().as_ptr().cast()) };
        return;
    }
    #[derive(Clone, Copy)]
    enum Format {
        Rgba8888,
        Rgb565,
    }
    let format = match format {
        HardwareBufferFormat::R8G8B8A8_UNORM | HardwareBufferFormat::R8G8B8X8_UNORM => {
            Format::Rgba8888
        }
        HardwareBufferFormat::R5G6B5_UNORM => Format::Rgb565,
        _ => {
            // SAFETY: every successful lock must be paired with this call.
            unsafe { ANativeWindow_unlockAndPost(window.ptr().as_ptr().cast()) };
            return;
        }
    };
    let bpp = match format {
        Format::Rgba8888 => 4,
        Format::Rgb565 => 2,
    };
    if buffer.bits.is_null() || buffer.stride < buffer.width || buffer.stride < 0 {
        // SAFETY: every successful lock must be paired with this call.
        unsafe { ANativeWindow_unlockAndPost(window.ptr().as_ptr().cast()) };
        return;
    }
    let stride = buffer.stride as usize;
    // SAFETY: ANativeWindow_lock grants writable storage for stride * height pixels
    // in the reported format. No other reference aliases it until unlock-and-post.
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(buffer.bits.cast::<u8>(), stride * dst_h * bpp)
    };
    let src_w = w as usize;
    let src_h = h as usize;
    if pixels.len() < src_w.saturating_mul(src_h).saturating_mul(4) {
        // SAFETY: every successful lock must be paired with this call.
        unsafe { ANativeWindow_unlockAndPost(window.ptr().as_ptr().cast()) };
        return;
    }
    let scale_x = dst_w != src_w;
    let scale_y = dst_h != src_h;
    // Map source columns once per frame instead of dividing for every pixel of every row.
    let xs: Vec<usize> = if scale_x {
        (0..dst_w).map(|x| x * src_w / dst_w).collect()
    } else {
        Vec::new()
    };
    match format {
        Format::Rgba8888 => {
            for y in 0..dst_h {
                let sy = if scale_y { y * src_h / dst_h } else { y };
                let src = &pixels[sy * src_w * 4..(sy + 1) * src_w * 4];
                let at = y * stride * 4;
                let dst = &mut bytes[at..at + dst_w * 4];
                if scale_x {
                    swizzle_bgra_scaled_row(src, dst, &xs);
                } else {
                    swizzle_bgra_row(src, dst);
                }
            }
        }
        Format::Rgb565 => {
            for y in 0..dst_h {
                let sy = if scale_y { y * src_h / dst_h } else { y };
                let src = &pixels[sy * src_w * 4..(sy + 1) * src_w * 4];
                let at = y * stride * 2;
                let dst = &mut bytes[at..at + dst_w * 2];
                if scale_x {
                    pack_bgr565_scaled_row(src, dst, &xs);
                } else {
                    pack_bgr565_row(src, dst);
                }
            }
        }
    }
    // SAFETY: release and post the writable buffer acquired above.
    unsafe { ANativeWindow_unlockAndPost(window.ptr().as_ptr().cast()) };
}
