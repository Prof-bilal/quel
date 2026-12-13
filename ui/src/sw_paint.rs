//! Minimal pure-Rust CPU software rasterizer for `egui::ClippedPrimitive`
//! targeting Wayland `wl_shm` `Format::Argb8888` (little-endian premultiplied BGRA).

use egui::{
    ClippedPrimitive, ImageData, TextureId, TexturesDelta,
    epaint::{Mesh, Primitive, Vertex},
};
use std::collections::HashMap;

struct Texture {
    w: usize,
    h: usize,
    /// Premultiplied RGBA8 pixels.
    rgba: Vec<u8>,
}

#[derive(Default)]
pub struct SwPainter {
    textures: HashMap<TextureId, Texture>,
}

impl SwPainter {
    pub fn update_textures(&mut self, delta: &TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let (w, h, pixels): (usize, usize, Vec<u8>) = match &image_delta.image {
                ImageData::Color(img) => {
                    let mut buf = Vec::with_capacity(img.pixels.len() * 4);
                    for c in &img.pixels {
                        buf.extend_from_slice(&c.to_array());
                    }
                    (img.size[0], img.size[1], buf)
                }
            };
            if let Some([ox, oy]) = image_delta.pos {
                if let Some(dst) = self.textures.get_mut(id) {
                    for y in 0..h {
                        let dy = oy + y;
                        if dy >= dst.h {
                            break;
                        }
                        let row_len = w.min(dst.w.saturating_sub(ox)) * 4;
                        let src_off = y * w * 4;
                        let dst_off = (dy * dst.w + ox) * 4;
                        dst.rgba[dst_off..dst_off + row_len]
                            .copy_from_slice(&pixels[src_off..src_off + row_len]);
                    }
                }
            } else {
                self.textures.insert(*id, Texture { w, h, rgba: pixels });
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn clear_rect(buf: &mut [u8], stride_px: usize, height_px: usize, rect: [i32; 4]) {
        let x0 = rect[0].clamp(0, stride_px as i32) as usize;
        let y0 = rect[1].clamp(0, height_px as i32) as usize;
        let x1 = rect[2].clamp(0, stride_px as i32) as usize;
        let y1 = rect[3].clamp(0, height_px as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let row_bytes = (x1 - x0) * 4;
        for y in y0..y1 {
            let off = (y * stride_px + x0) * 4;
            buf[off..off + row_bytes].fill(0);
        }
    }

    pub fn paint(
        &self,
        buf: &mut [u8],
        width_px: usize,
        height_px: usize,
        ppp: f32,
        shapes: &[ClippedPrimitive],
    ) {
        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in shapes
        {
            let Primitive::Mesh(mesh) = primitive else {
                continue;
            };
            let cx0 = (clip_rect.min.x * ppp).floor().max(0.0) as i32;
            let cy0 = (clip_rect.min.y * ppp).floor().max(0.0) as i32;
            let cx1 = (clip_rect.max.x * ppp).ceil().min(width_px as f32) as i32;
            let cy1 = (clip_rect.max.y * ppp).ceil().min(height_px as f32) as i32;
            if cx0 >= cx1 || cy0 >= cy1 {
                continue;
            }
            let tex = self.textures.get(&mesh.texture_id);
            rasterize_mesh(buf, width_px, ppp, [cx0, cy0, cx1, cy1], mesh, tex);
        }
    }
}

#[inline(always)]
fn premul_mul(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}

#[inline(always)]
fn blend_bgra(dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa: u8) {
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst[0] = sb;
        dst[1] = sg;
        dst[2] = sr;
        dst[3] = 255;
        return;
    }
    let inv = 255 - sa as u32;
    dst[0] = (sb as u32 + ((dst[0] as u32 * inv + 127) / 255)).min(255) as u8;
    dst[1] = (sg as u32 + ((dst[1] as u32 * inv + 127) / 255)).min(255) as u8;
    dst[2] = (sr as u32 + ((dst[2] as u32 * inv + 127) / 255)).min(255) as u8;
    dst[3] = (sa as u32 + ((dst[3] as u32 * inv + 127) / 255)).min(255) as u8;
}

#[inline(always)]
fn sample_nearest(tex: &Texture, u: f32, v: f32) -> [u8; 4] {
    let tx = ((u.clamp(0.0, 1.0) * (tex.w as f32 - 1.0)) + 0.5) as usize;
    let ty = ((v.clamp(0.0, 1.0) * (tex.h as f32 - 1.0)) + 0.5) as usize;
    let off = (ty.min(tex.h - 1) * tex.w + tx.min(tex.w - 1)) * 4;
    [
        tex.rgba[off],
        tex.rgba[off + 1],
        tex.rgba[off + 2],
        tex.rgba[off + 3],
    ]
}

fn rasterize_mesh(
    buf: &mut [u8],
    stride_px: usize,
    ppp: f32,
    clip: [i32; 4],
    mesh: &Mesh,
    tex: Option<&Texture>,
) {
    for tri in mesh.indices.chunks_exact(3) {
        let v0 = &mesh.vertices[tri[0] as usize];
        let v1 = &mesh.vertices[tri[1] as usize];
        let v2 = &mesh.vertices[tri[2] as usize];
        rasterize_tri(buf, stride_px, ppp, clip, v0, v1, v2, tex);
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_tri(
    buf: &mut [u8],
    stride_px: usize,
    ppp: f32,
    clip: [i32; 4],
    v0: &Vertex,
    v1: &Vertex,
    v2: &Vertex,
    tex: Option<&Texture>,
) {
    let (x0, y0) = (v0.pos.x * ppp, v0.pos.y * ppp);
    let (x1, y1) = (v1.pos.x * ppp, v1.pos.y * ppp);
    let (x2, y2) = (v2.pos.x * ppp, v2.pos.y * ppp);

    let min_x = (x0.min(x1).min(x2).floor() as i32).max(clip[0]);
    let min_y = (y0.min(y1).min(y2).floor() as i32).max(clip[1]);
    let max_x = (x0.max(x1).max(x2).ceil() as i32).min(clip[2]);
    let max_y = (y0.max(y1).max(y2).ceil() as i32).min(clip[3]);
    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let mut area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
    if area.abs() < 1e-4 {
        return;
    }
    let (a, b, c) = if area < 0.0 {
        area = -area;
        (v0, v2, v1)
    } else {
        (v0, v1, v2)
    };
    let (ax, ay) = (a.pos.x * ppp, a.pos.y * ppp);
    let (bx, by) = (b.pos.x * ppp, b.pos.y * ppp);
    let (cx, cy) = (c.pos.x * ppp, c.pos.y * ppp);
    let inv_area = 1.0 / area;

    let flat_color = a.color == b.color && b.color == c.color;
    let c_arr = a.color.to_array();
    let solid_white_uv = a.uv.x == 0.0
        && a.uv.y == 0.0
        && b.uv.x == 0.0
        && b.uv.y == 0.0
        && c.uv.x == 0.0
        && c.uv.y == 0.0;

    let ca = a.color.to_array();
    let cb = b.color.to_array();
    let cc = c.color.to_array();

    for py in min_y..max_y {
        let fy = py as f32 + 0.5;
        let row_off = py as usize * stride_px * 4;
        for px in min_x..max_x {
            let fx = px as f32 + 0.5;
            let w0 = (cx - bx) * (fy - by) - (cy - by) * (fx - bx);
            let w1 = (ax - cx) * (fy - cy) - (ay - cy) * (fx - cx);
            let w2 = (bx - ax) * (fy - ay) - (by - ay) * (fx - ax);
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let l0 = w0 * inv_area;
            let l1 = w1 * inv_area;
            let l2 = w2 * inv_area;

            let (vr, vg, vb, va) = if flat_color {
                (c_arr[0], c_arr[1], c_arr[2], c_arr[3])
            } else {
                (
                    (ca[0] as f32 * l0 + cb[0] as f32 * l1 + cc[0] as f32 * l2) as u8,
                    (ca[1] as f32 * l0 + cb[1] as f32 * l1 + cc[1] as f32 * l2) as u8,
                    (ca[2] as f32 * l0 + cb[2] as f32 * l1 + cc[2] as f32 * l2) as u8,
                    (ca[3] as f32 * l0 + cb[3] as f32 * l1 + cc[3] as f32 * l2) as u8,
                )
            };

            let (sr, sg, sb, sa) = if solid_white_uv {
                (vr, vg, vb, va)
            } else if let Some(t) = tex {
                let u = a.uv.x * l0 + b.uv.x * l1 + c.uv.x * l2;
                let v = a.uv.y * l0 + b.uv.y * l1 + c.uv.y * l2;
                let [tr, tg, tb, ta] = sample_nearest(t, u, v);
                (
                    premul_mul(vr, tr),
                    premul_mul(vg, tg),
                    premul_mul(vb, tb),
                    premul_mul(va, ta),
                )
            } else {
                (vr, vg, vb, va)
            };

            let off = row_off + px as usize * 4;
            blend_bgra(&mut buf[off..off + 4], sr, sg, sb, sa);
        }
    }
}
