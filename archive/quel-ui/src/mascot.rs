use crate::{mascot_cpu, state::Look};
use egui::{Color32, Rect, TextureHandle, TextureOptions, Ui, pos2};
use glow::HasContext;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
struct GlBackend {
    program: glow::Program,
    vao: glow::VertexArray,
    wool_loc: Option<glow::UniformLocation>,
    parts_loc: Option<glow::UniformLocation>,
    motion_loc: Option<glow::UniformLocation>,
}

pub struct Renderer {
    gl: Option<GlBackend>,
    baked: RefCell<HashMap<Look, TextureHandle>>,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Self {
        unsafe {
            let program = gl.create_program().unwrap();
            for (kind, source) in [
                (
                    glow::VERTEX_SHADER,
                    "#version 330 core\nout vec2 uv;void main(){uv=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);gl_Position=vec4(uv,0.,1.);}",
                ),
                (glow::FRAGMENT_SHADER, include_str!("ghost.frag")),
            ] {
                let shader = gl.create_shader(kind).unwrap();
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                assert!(
                    gl.get_shader_compile_status(shader),
                    "{}",
                    gl.get_shader_info_log(shader)
                );
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            assert!(
                gl.get_program_link_status(program),
                "{}",
                gl.get_program_info_log(program)
            );
            let wool_loc = gl.get_uniform_location(program, "wool");
            let parts_loc = gl.get_uniform_location(program, "parts");
            let motion_loc = gl.get_uniform_location(program, "motion");
            Self {
                gl: Some(GlBackend {
                    program,
                    vao: gl.create_vertex_array().unwrap(),
                    wool_loc,
                    parts_loc,
                    motion_loc,
                }),
                baked: RefCell::new(HashMap::new()),
            }
        }
    }

    pub fn software() -> Self {
        Self {
            gl: None,
            baked: RefCell::new(HashMap::new()),
        }
    }

    pub fn draw(&self, ui: &Ui, rect: Rect, l: Look, angle: f32, t: f32, active: bool) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let Some(gl_b) = self.gl else {
            self.draw_baked(ui, rect, l);
            return;
        };
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |_, p| {
                let gl = p.gl();
                unsafe {
                    gl.use_program(Some(gl_b.program));
                    gl.bind_vertex_array(Some(gl_b.vao));
                    let [r, g, b] = l.color.map(|v| v as f32 / 255.);
                    gl.uniform_3_f32(gl_b.wool_loc.as_ref(), r, g, b);
                    gl.uniform_4_f32(
                        gl_b.parts_loc.as_ref(),
                        l.shape as f32,
                        l.hat as f32,
                        l.eyes as f32,
                        l.prop as f32,
                    );
                    gl.uniform_4_f32(
                        gl_b.motion_loc.as_ref(),
                        angle,
                        t,
                        l.mood as f32,
                        active as u8 as f32,
                    );
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    gl.bind_vertex_array(None);
                }
            })),
        });
    }

    /// Always uses the cached CPU-baked sprite — zero GPU shader invocations for static thumbnails.
    pub fn draw_thumbnail(&self, ui: &Ui, rect: Rect, l: Look) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        self.draw_baked(ui, rect, l);
    }

    fn draw_baked(&self, ui: &Ui, rect: Rect, l: Look) {
        let mut cache = self.baked.borrow_mut();
        let tex = cache.entry(l).or_insert_with(|| {
            let img = mascot_cpu::bake_mascot(l, 96, 0.0);
            ui.ctx()
                .load_texture(format!("mascot-{l:?}"), img, TextureOptions::LINEAR)
        });
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
impl Renderer {
    pub fn headless() -> Self {
        Self::software()
    }
}
