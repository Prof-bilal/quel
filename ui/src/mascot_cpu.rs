//! Pure-Rust CPU port of `ghost.frag` (analytic ray-ellipsoid mascot baker).
//! Used for all mascots in Low/Static Mode (0% GPU) and for static thumbnails
//! in Alive Mode (roster & chat icons).

use crate::state::Look;
use egui::{Color32, ColorImage};

#[derive(Clone, Copy)]
struct Vec3(f32, f32, f32);

impl Vec3 {
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn mul_s(self, s: f32) -> Self {
        Self(self.0 * s, self.1 * s, self.2 * s)
    }
    fn div(self, o: Self) -> Self {
        Self(self.0 / o.0, self.1 / o.1, self.2 / o.2)
    }
    fn dot(self, o: Self) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn norm(self) -> Self {
        let len = self.dot(self).sqrt().max(1e-8);
        self.mul_s(1.0 / len)
    }
}

fn turn(a: f32, x: f32, y: f32) -> (f32, f32) {
    let (s, c) = a.sin_cos();
    // Matches GLSL column-major mat2(cos, sin, -sin, cos) * vec2(x, y)
    (c * x - s * y, s * x + c * y)
}

fn turn_t(a: f32, x: f32, y: f32) -> (f32, f32) {
    let (s, c) = a.sin_cos();
    (c * x + s * y, -s * x + c * y)
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn noise(p: Vec3) -> f32 {
    let mut px = fract(p.0 * 0.1031);
    let mut py = fract(p.1 * 0.1031);
    let mut pz = fract(p.2 * 0.1031);
    let d = px * (py + 33.33) + py * (pz + 33.33) + pz * (px + 33.33);
    px += d;
    py += d;
    pz += d;
    fract((px + py) * pz)
}

struct Hit {
    closest: f32,
    n: Vec3,
    albedo: Vec3,
    fiber: f32,
}

impl Hit {
    fn oval(&mut self, ro: Vec3, rd: Vec3, p: Vec3, r: Vec3, color: Vec3, tilt: f32, felt: f32) {
        let mut o = ro.sub(p);
        let mut d = rd;
        if tilt != 0.0 {
            let (ox, oy) = turn(tilt, o.0, o.1);
            let (dx, dy) = turn(tilt, d.0, d.1);
            o.0 = ox;
            o.1 = oy;
            d.0 = dx;
            d.1 = dy;
        }
        o = o.div(r);
        d = d.div(r);
        let a = d.dot(d);
        let b = d.dot(o);
        let h = b * b - a * (o.dot(o) - 1.0);
        if h <= 0.0 {
            return;
        }
        let t = (-b - h.sqrt()) / a;
        if t >= self.closest {
            return;
        }
        self.closest = t;
        let mut n = o.add(d.mul_s(t)).div(r).norm();
        if tilt != 0.0 {
            let (nx, ny) = turn_t(tilt, n.0, n.1);
            n.0 = nx;
            n.1 = ny;
        }
        self.n = n;
        self.albedo = color;
        self.fiber = felt;
    }

    fn part(&mut self, ro: Vec3, rd: Vec3, p: Vec3, r: Vec3, c: Vec3) {
        self.oval(ro, rd, p, r, c, 0.0, 0.0);
    }
}

pub fn bake_mascot(l: Look, size: usize, yaw: f32) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; size * size];
    let wool = Vec3(
        l.color[0] as f32 / 255.0,
        l.color[1] as f32 / 255.0,
        l.color[2] as f32 / 255.0,
    );
    let ink = Vec3(0.105, 0.083, 0.135);
    let orange = Vec3(1.0, 0.49, 0.11);
    let gold = Vec3(1.0, 0.77, 0.33);
    let light = Vec3(-0.6, 0.87, 0.81).norm();
    let sx = if l.shape == 2 {
        0.85
    } else if l.shape == 3 {
        1.17
    } else {
        1.0
    };
    let sy = if l.shape == 2 {
        1.1
    } else if l.shape == 3 {
        0.79
    } else {
        1.0
    };
    let blink = if l.mood == 2 { 0.2 } else { 1.0 };

    for py in 0..size {
        // Flip Y so uv.y = +1 at top, -1 at bottom (matching OpenGL fragment UV)
        let v = 1.0 - 2.0 * ((py as f32 + 0.5) / size as f32);
        for px in 0..size {
            let u = 2.0 * ((px as f32 + 0.5) / size as f32) - 1.0;
            let mut ro = Vec3(u * 1.05, v * 1.05, 3.0);
            let mut rd = Vec3(0.0, 0.0, -1.0);
            if yaw != 0.0 {
                let (rx, rz) = turn(yaw, ro.0, ro.2);
                let (dx, dz) = turn(yaw, rd.0, rd.2);
                ro.0 = rx;
                ro.2 = rz;
                rd.0 = dx;
                rd.2 = dz;
            }
            ro = Vec3(ro.0 / sx, ro.1 / sy, ro.2);
            rd = Vec3(rd.0 / sx, rd.1 / sy, rd.2);

            let mut hit = Hit {
                closest: 30.0,
                n: Vec3(0.0, 0.0, 1.0),
                albedo: wool,
                fiber: 0.0,
            };

            hit.oval(
                ro,
                rd,
                Vec3(0.0, 0.02, 0.0),
                Vec3(0.605, if l.shape == 1 { 0.61 } else { 0.736 }, 0.56),
                wool,
                0.0,
                1.0,
            );
            if l.shape != 1 {
                for j in -1..=1 {
                    let f = j as f32;
                    hit.oval(
                        ro,
                        rd,
                        Vec3(0.327 * f, -0.42 + 0.03 * f.cos(), 0.0),
                        Vec3(0.262, 0.30, 0.415 - 0.075 * f.abs()),
                        wool,
                        0.0,
                        1.0,
                    );
                }
            }
            for i in [-1, 1] {
                let s = i as f32;
                hit.oval(
                    ro,
                    rd,
                    Vec3(0.63 * s, -0.14, 0.085),
                    Vec3(0.243, 0.135, 0.144),
                    wool,
                    s * 0.48,
                    1.0,
                );
                let y = 0.131 + if l.mood == 1 { 0.055 * s } else { 0.0 };
                hit.part(
                    ro,
                    rd,
                    Vec3(0.182 * s, y, 0.54),
                    Vec3(0.064, 0.102 * blink, 0.04),
                    ink,
                );
                if blink > 0.7 {
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.182 * s - 0.015, y + 0.037, 0.578),
                        Vec3(0.017, 0.017, 0.017),
                        Vec3(1.0, 1.0, 1.0),
                    );
                }
                hit.part(
                    ro,
                    rd,
                    Vec3(0.30 * s, -0.019, 0.485),
                    Vec3(0.083, 0.043, 0.023),
                    Vec3(1.0, 0.48, 0.52),
                );
                if l.hat == 1 {
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.593 * s, 0.125, 0.0),
                        Vec3(0.132, 0.211, 0.195),
                        ink,
                    );
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.673 * s, 0.125, 0.075),
                        Vec3(0.068, 0.14, 0.123),
                        gold,
                    );
                }
                if l.eyes > 0 {
                    let d = if l.eyes == 2 { 0.19 } else { 0.13 };
                    hit.part(
                        ro,
                        rd,
                        Vec3(s * 0.205, 0.13, 0.574),
                        Vec3(d, d, 0.158),
                        if l.eyes == 2 { orange } else { ink },
                    );
                    hit.part(
                        ro,
                        rd,
                        Vec3(s * 0.205, 0.13, 0.62),
                        Vec3(d * 0.81, d * 0.81, 0.122),
                        Vec3(0.13, 0.21, 0.29),
                    );
                    hit.oval(
                        ro,
                        rd,
                        Vec3(s * 0.205 - 0.033, 0.165, 0.744),
                        Vec3(0.05, 0.021, 0.01),
                        Vec3(0.62, 0.85, 0.94),
                        -0.7,
                        0.0,
                    );
                }
            }
            for i in -3..=3 {
                let x = i as f32 * 0.024;
                hit.part(
                    ro,
                    rd,
                    Vec3(x, -0.048 + 7.0 * x * x, 0.558),
                    Vec3(0.018, 0.018, 0.018),
                    ink,
                );
            }
            if l.eyes > 0 {
                hit.part(ro, rd, Vec3(0.0, 0.13, 0.59), Vec3(0.115, 0.027, 0.03), ink);
            }
            if l.hat == 1 {
                hit.part(ro, rd, Vec3(0.0, 0.6, 0.0), Vec3(0.45, 0.182, 0.13), ink);
                hit.oval(
                    ro,
                    rd,
                    Vec3(0.467, -0.053, 0.451),
                    Vec3(0.24, 0.022, 0.028),
                    ink,
                    -0.42,
                    0.0,
                );
                hit.part(
                    ro,
                    rd,
                    Vec3(0.286, -0.127, 0.52),
                    Vec3(0.094, 0.045, 0.054),
                    orange,
                );
            }
            if l.hat >= 2 {
                hit.part(
                    ro,
                    rd,
                    Vec3(0.0, 0.487, 0.0),
                    Vec3(0.60, 0.314, 0.546),
                    orange,
                );
                hit.part(
                    ro,
                    rd,
                    Vec3(0.0, 0.428, 0.138),
                    Vec3(0.642, 0.074, 0.58),
                    gold,
                );
                if l.hat == 2 {
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.0, 0.594, 0.3),
                        Vec3(0.07, 0.211, 0.184),
                        gold,
                    );
                } else {
                    hit.oval(
                        ro,
                        rd,
                        Vec3(0.07, 0.82, 0.0),
                        Vec3(0.129, 0.129, 0.129),
                        gold,
                        0.0,
                        1.0,
                    );
                }
            }
            if l.prop == 1 {
                hit.oval(
                    ro,
                    rd,
                    Vec3(-0.62, -0.185, 0.46),
                    Vec3(0.058, 0.317, 0.042),
                    gold,
                    0.21,
                    0.0,
                );
                hit.part(
                    ro,
                    rd,
                    Vec3(-0.67, 0.09, 0.46),
                    Vec3(0.135, 0.127, 0.042),
                    orange,
                );
                hit.part(
                    ro,
                    rd,
                    Vec3(-0.67, 0.153, 0.5),
                    Vec3(0.068, 0.078, 0.03),
                    ink,
                );
                hit.oval(
                    ro,
                    rd,
                    Vec3(-0.62, -0.226, 0.52),
                    Vec3(0.119, 0.113, 0.086),
                    wool,
                    0.0,
                    1.0,
                );
            }
            if l.prop == 2 {
                for i in -6..=6 {
                    let y = i as f32 * 0.037;
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.287, -0.307 + y, 0.542),
                        Vec3(0.251, 0.064, 0.038),
                        orange,
                    );
                    hit.part(
                        ro,
                        rd,
                        Vec3(0.287, -0.307 + y, 0.582),
                        Vec3(0.21, 0.039, 0.023),
                        Vec3(1.0, 0.95, 0.83),
                    );
                    if i % 3 == 0 {
                        hit.part(
                            ro,
                            rd,
                            Vec3(0.28, -0.307 + y, 0.611),
                            Vec3(0.13, 0.012, 0.01),
                            if i == 6 { ink } else { orange },
                        );
                    }
                }
            }
            if hit.closest > 20.0 {
                continue;
            }
            let pos = ro.add(rd.mul_s(hit.closest));
            let grain = noise(Vec3(
                (pos.0 * 149.0).floor(),
                (pos.1 * 149.0).floor(),
                (pos.2 * 149.0).floor(),
            )) - 0.5;
            let diffuse = hit.n.dot(light).max(0.0);
            let neg_rd = rd.norm().mul_s(-1.0);
            let rim = (1.0 - hit.n.dot(neg_rd).clamp(0.0, 1.0)).powi(2);
            let shade_k = 0.725 + 0.35 * diffuse + 0.15 * grain * hit.fiber;
            let r = (hit.albedo.0 * shade_k + 0.12 * rim + 0.045 * diffuse).clamp(0.0, 1.0);
            let g = (hit.albedo.1 * shade_k + 0.12 * rim + 0.022 * diffuse).clamp(0.0, 1.0);
            let b = (hit.albedo.2 * shade_k + 0.12 * rim).clamp(0.0, 1.0);
            pixels[py * size + px] =
                Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
        }
    }
    ColorImage::new([size, size], pixels)
}
