//! Seat and output handlers adapted from SCTK simple_layer (assets/SCTK-LICENSE.txt).

use std::num::NonZeroU32;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};

struct Host {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    input: egui::RawInput,
    scale: i32,

    exit: bool,
    first_configure: bool,

    width: u32,
    height: u32,

    layer: LayerSurface,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    keyboard_focus: bool,
    repeat: Option<(KeyEvent, Instant)>,
    pointer: Option<wl_pointer::WlPointer>,
}

impl CompositorHandler for Host {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
        self.scale = _new_factor.max(1);
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Host {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for Host {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.width = NonZeroU32::new(configure.new_size.0).map_or(256, NonZeroU32::get);
        self.height = NonZeroU32::new(configure.new_size.1).map_or(256, NonZeroU32::get);

        if self.first_configure {
            self.first_configure = false;
        }
    }
}

impl SeatHandler for Host {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let keyboard = self
                .seat_state
                .get_keyboard(qh, &seat, None)
                .expect("Failed to create keyboard");
            self.keyboard = Some(keyboard);
        }

        if capability == Capability::Pointer && self.pointer.is_none() {
            let pointer = self
                .seat_state
                .get_pointer(qh, &seat)
                .expect("Failed to create pointer");
            self.pointer = Some(pointer);
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_some() {
            self.keyboard.take().unwrap().release();
        }

        if capability == Capability::Pointer && self.pointer.is_some() {
            self.pointer.take().unwrap().release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Host {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _keysyms: &[Keysym],
    ) {
        if self.layer.wl_surface() == surface {
            self.keyboard_focus = true;
            self.input.events.push(Event::WindowFocused(true));
        }
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.layer.wl_surface() == surface {
            self.keyboard_focus = false;
            self.repeat = None;
            self.input.events.push(Event::WindowFocused(false));
        }
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if !self.input.modifiers.ctrl
            && (event.utf8.is_some()
                || matches!(
                    event.keysym,
                    Keysym::BackSpace
                        | Keysym::Delete
                        | Keysym::Left
                        | Keysym::Right
                        | Keysym::Up
                        | Keysym::Down
                ))
        {
            self.repeat = Some((
                event.clone(),
                Instant::now() + std::time::Duration::from_millis(430),
            ));
        }
        self.key(event, true);
    }
    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event, true);
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self
            .repeat
            .as_ref()
            .is_some_and(|(key, _)| key.raw_code == event.raw_code)
        {
            self.repeat = None;
        }
        self.key(event, false);
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        m: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.input.modifiers = egui::Modifiers {
            alt: m.alt,
            shift: m.shift,
            ctrl: m.ctrl,
            command: m.ctrl,
            mac_cmd: false,
        };
    }
}
impl PointerHandler for Host {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        use PointerEventKind::*;
        for event in events {
            // Ignore events for other surfaces
            if &event.surface != self.layer.wl_surface() {
                continue;
            }

            let pos = egui::pos2(event.position.0 as f32, event.position.1 as f32);
            self.input.events.push(match event.kind {
                Leave { .. } => Event::PointerGone,
                Press { button, .. } | Release { button, .. } => Event::PointerButton {
                    pos,
                    button: if button == 273 {
                        egui::PointerButton::Secondary
                    } else {
                        egui::PointerButton::Primary
                    },
                    pressed: matches!(event.kind, Press { .. }),
                    modifiers: self.input.modifiers,
                },
                Axis { vertical, .. } => Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -vertical.absolute as f32 * 2.),
                    modifiers: self.input.modifiers,
                },
                _ => Event::PointerMoved(pos),
            });
        }
    }
}
delegate_compositor!(Host);
delegate_output!(Host);

delegate_seat!(Host);
delegate_keyboard!(Host);
delegate_pointer!(Host);

delegate_layer!(Host);
delegate_shm!(Host);

delegate_registry!(Host);

impl ShmHandler for Host {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Host {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}
use egui::Event;
use glow::HasContext;
use glutin::{
    config::ConfigTemplateBuilder,
    context::ContextAttributesBuilder,
    display::{Display, DisplayApiPreference, GlDisplay},
    prelude::*,
    surface::{SurfaceAttributesBuilder, WindowSurface},
};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use std::{
    os::fd::{AsFd, AsRawFd},
    ptr::NonNull,
    sync::Arc,
    time::Instant,
};
use wayland_client::Proxy;
impl Host {
    fn key(&mut self, event: KeyEvent, pressed: bool) {
        use egui::Key;
        let modifiers = self.input.modifiers;
        let key = match event.keysym {
            Keysym::Return | Keysym::KP_Enter => Some(Key::Enter),
            Keysym::Escape => Some(Key::Escape),
            Keysym::Tab => Some(Key::Tab),
            Keysym::BackSpace => Some(Key::Backspace),
            Keysym::Delete => Some(Key::Delete),
            Keysym::Left => Some(Key::ArrowLeft),
            Keysym::Right => Some(Key::ArrowRight),
            Keysym::Up => Some(Key::ArrowUp),
            Keysym::Down => Some(Key::ArrowDown),
            Keysym::Home => Some(Key::Home),
            Keysym::End => Some(Key::End),
            k => k
                .key_char()
                .and_then(|c| Key::from_name(&c.to_ascii_uppercase().to_string())),
        };
        if let Some(key) = key {
            self.input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
            if pressed && modifiers.ctrl {
                match key {
                    Key::V => {
                        if let Ok(s) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                            self.input.events.push(Event::Paste(s))
                        }
                    }
                    Key::C => self.input.events.push(Event::Copy),
                    Key::X => self.input.events.push(Event::Cut),
                    _ => {}
                }
            }
        }
        if pressed
            && !modifiers.ctrl
            && !modifiers.alt
            && let Some(text) = event.utf8
            && !text.chars().any(char::is_control)
        {
            self.input.events.push(Event::Text(text));
        }
    }
}
pub fn run(
    instance: &crate::Instance,
    mode: crate::state::UiMode,
) -> Result<Option<crate::state::UiMode>, Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let comp = CompositorState::bind(&globals, &qh)?;
    let shell = LayerShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let layer = shell.create_layer_surface(
        &qh,
        comp.create_surface(&qh),
        Layer::Top,
        Some("quel"),
        None,
    );
    layer.set_anchor(Anchor::all());
    layer.set_size(0, 0);
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    layer.commit();
    let mut host = Host {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        input: Default::default(),
        scale: 1,
        exit: false,
        first_configure: true,
        width: 1,
        height: 1,
        layer,
        keyboard: None,
        keyboard_focus: false,
        repeat: None,
        pointer: None,
    };
    while host.first_configure && !host.exit {
        queue.blocking_dispatch(&mut host)?;
    }
    match mode {
        crate::state::UiMode::Low => run_shm(&conn, &mut queue, &comp, &mut host, instance),
        crate::state::UiMode::Alive => run_gl(&conn, &mut queue, &comp, &mut host, instance),
    }
}

fn handle_clipboard(
    app: &mut crate::App,
    clipboard: &mut Option<arboard::Clipboard>,
    commands: Vec<egui::OutputCommand>,
) {
    for cmd in commands {
        if let egui::OutputCommand::CopyText(text) = cmd {
            if clipboard.is_none() {
                *clipboard = arboard::Clipboard::new().ok();
            }
            let success = clipboard.as_mut().is_some_and(|c| c.set_text(text).is_ok());
            app.plugin_copy_result(success);
        }
    }
}

fn update_input_regions(
    comp: &CompositorState,
    host: &Host,
    ctx: &egui::Context,
    app: &mut crate::App,
    last_regions: &mut Vec<egui::Rect>,
) -> Result<(), Box<dyn std::error::Error>> {
    if egui::Popup::is_any_open(ctx) {
        ctx.memory(|m| {
            for layer in m.layer_ids() {
                if layer.order == egui::Order::Foreground
                    && m.areas().is_visible(&layer)
                    && let Some(rect) = m.area_rect(layer.id)
                {
                    app.regions.push(rect);
                }
            }
        });
    }
    if app.regions != *last_regions {
        let region = smithay_client_toolkit::compositor::Region::new(comp)?;
        for r in &app.regions {
            region.add(
                r.left().floor() as i32,
                r.top().floor() as i32,
                r.width().ceil() as i32,
                r.height().ceil() as i32,
            );
        }
        host.layer
            .wl_surface()
            .set_input_region(Some(region.wl_region()));
        last_regions.clone_from(&app.regions);
    }
    Ok(())
}

fn poll_wayland(
    conn: &Connection,
    queue: &mut wayland_client::EventQueue<Host>,
    instance: &crate::Instance,
    deadline: Option<Instant>,
) -> Result<(), Box<dyn std::error::Error>> {
    queue.flush()?;
    if let Some(guard) = queue.prepare_read() {
        let mut fds = [conn.as_fd().as_raw_fd(), instance.0.as_raw_fd()].map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
        let timeout_ms = match deadline {
            None => -1,
            Some(dl) => {
                (dl.saturating_duration_since(Instant::now()).as_millis() as i32).saturating_add(1)
            }
        };
        unsafe {
            libc::poll(fds.as_mut_ptr(), 2, timeout_ms);
        }
        if fds[0].revents != 0 {
            guard.read()?;
        }
    }
    Ok(())
}

fn run_shm(
    conn: &Connection,
    queue: &mut wayland_client::EventQueue<Host>,
    comp: &CompositorState,
    host: &mut Host,
    instance: &crate::Instance,
) -> Result<Option<crate::state::UiMode>, Box<dyn std::error::Error>> {
    let ctx = egui::Context::default();
    let mut app = crate::App::new_software(&ctx);
    app.set_overlay(true);
    let mut painter = crate::sw_paint::SwPainter::default();
    let start = Instant::now();
    let mut size = [0u32, 0u32];
    let mut pool: Option<SlotPool> = None;
    let mut clipboard = None;
    let mut dirty = true;
    let mut deadline: Option<Instant> = Some(start);
    let mut last_regions = Vec::new();
    let mut prev_dirty_rects: Vec<[i32; 4]> = Vec::new();
    let mut frames = 0u64;
    let bench = std::env::args().any(|arg| arg == "--benchmark");
    let mut next_mode = None;

    while !host.exit && !app.quit {
        dirty |= queue.dispatch_pending(host)? > 0 && !host.input.events.is_empty();
        if let Some(cmd) = instance.poll_cmd() {
            match cmd {
                crate::InstanceCmd::Show => {
                    app.hidden = false;
                    dirty = true;
                }
                crate::InstanceCmd::SwitchMode(m) if m != crate::state::UiMode::Low => {
                    app.prepare_handoff(m);
                    next_mode = Some(m);
                    break;
                }
                _ => {
                    app.hidden = false;
                    dirty = true;
                }
            }
        }
        let pixels = [
            (host.width * host.scale as u32).max(1),
            (host.height * host.scale as u32).max(1),
        ];
        if pixels != size || (pool.is_none() && !app.hidden) {
            size = pixels;
            let byte_len = (size[0] as usize) * (size[1] as usize) * 4;
            pool = Some(SlotPool::new(byte_len.max(4096), &host.shm)?);
            host.layer.wl_surface().set_buffer_scale(host.scale);
            prev_dirty_rects.clear();
            dirty = true;
        }
        if let Some((event, due)) = &mut host.repeat
            && Instant::now() >= *due
        {
            *due = Instant::now() + std::time::Duration::from_millis(35);
            let event = event.clone();
            host.key(event, true);
            dirty = true;
        }
        let due_now = deadline.is_some_and(|dl| Instant::now() >= dl);
        if dirty || due_now {
            frames += 1;
            host.input.time = Some(start.elapsed().as_secs_f64());
            host.input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(host.width as f32, host.height as f32),
            ));
            host.input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(host.scale as f32);
            host.input.focused = host.keyboard_focus;
            let out = ctx.run(host.input.take(), |ctx| app.ui(ctx));
            if let Some(m) = app.switch_mode.take()
                && m != crate::state::UiMode::Low
            {
                app.prepare_handoff(m);
                next_mode = Some(m);
                break;
            }
            handle_clipboard(&mut app, &mut clipboard, out.platform_output.commands);
            update_input_regions(comp, host, &ctx, &mut app, &mut last_regions)?;
            let ppp = out.pixels_per_point;
            let shapes = ctx.tessellate(out.shapes, ppp);
            painter.update_textures(&out.textures_delta);

            if app.hidden {
                // Release SHM pages when hidden so PSS drops to minimum.
                pool = None;
                prev_dirty_rects.clear();
                host.layer.wl_surface().attach(None, 0, 0);
                host.layer.wl_surface().commit();
                #[cfg(target_env = "gnu")]
                unsafe {
                    libc::malloc_trim(0);
                }
            } else if let Some(p) = pool.as_mut() {
                let w = size[0] as i32;
                let h = size[1] as i32;
                let (buffer, canvas) = p.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
                // Only touch pixels inside previously drawn or currently drawn bounds
                // so untouched transparent desktop memfd pages stay unallocated!
                let mut cur_rects: Vec<[i32; 4]> = Vec::new();
                for s in &shapes {
                    if let egui::epaint::Primitive::Mesh(m) = &s.primitive
                        && !m.vertices.is_empty()
                    {
                        let r = m.calc_bounds().intersect(s.clip_rect);
                        if r.is_positive() {
                            cur_rects.push([
                                (r.min.x * ppp).floor().max(0.0) as i32,
                                (r.min.y * ppp).floor().max(0.0) as i32,
                                (r.max.x * ppp).ceil().min(w as f32) as i32,
                                (r.max.y * ppp).ceil().min(h as f32) as i32,
                            ]);
                        }
                    }
                }
                for r in &prev_dirty_rects {
                    crate::sw_paint::SwPainter::clear_rect(
                        canvas,
                        size[0] as usize,
                        size[1] as usize,
                        *r,
                    );
                }
                for r in &cur_rects {
                    crate::sw_paint::SwPainter::clear_rect(
                        canvas,
                        size[0] as usize,
                        size[1] as usize,
                        *r,
                    );
                }
                painter.paint(canvas, size[0] as usize, size[1] as usize, ppp, &shapes);
                let wl_surf = host.layer.wl_surface();
                buffer.attach_to(wl_surf)?;
                if prev_dirty_rects.is_empty() && cur_rects.is_empty() {
                    wl_surf.damage_buffer(0, 0, w, h);
                } else {
                    for r in prev_dirty_rects.iter().chain(cur_rects.iter()) {
                        wl_surf.damage_buffer(
                            r[0],
                            r[1],
                            (r[2] - r[0]).max(0),
                            (r[3] - r[1]).max(0),
                        );
                    }
                }
                wl_surf.commit();
                prev_dirty_rects = cur_rects;
                if frames == 2 {
                    #[cfg(target_env = "gnu")]
                    unsafe {
                        libc::malloc_trim(0);
                    }
                }
            }

            dirty = false;
            let raw_delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            deadline = if raw_delay == std::time::Duration::MAX && !bench {
                None // Strict 0 FPS idle: poll(-1), 0 wakeups/sec!
            } else {
                let ms = raw_delay.as_millis().min(3_600_000) as u64;
                Some(Instant::now() + std::time::Duration::from_millis(ms.max(16)))
            };
        }
        if let Some((_, due)) = host.repeat.as_ref() {
            deadline = Some(deadline.map_or(*due, |d| d.min(*due)));
        }
        poll_wayland(conn, queue, instance, deadline)?;
    }
    if bench {
        eprintln!(
            "[Low/SHM] {frames} frames in {:.2} seconds",
            start.elapsed().as_secs_f32()
        );
    }
    drop(clipboard);
    drop(pool);
    Ok(next_mode)
}

fn run_gl(
    conn: &Connection,
    queue: &mut wayland_client::EventQueue<Host>,
    comp: &CompositorState,
    host: &mut Host,
    instance: &crate::Instance,
) -> Result<Option<crate::state::UiMode>, Box<dyn std::error::Error>> {
    // The connection and layer outlive the EGL display, context and surface.
    let dh = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
        NonNull::new(conn.backend().display_ptr().cast()).unwrap(),
    ));
    let wh = RawWindowHandle::Wayland(WaylandWindowHandle::new(
        NonNull::new(host.layer.wl_surface().id().as_ptr().cast()).unwrap(),
    ));
    let nz = |x: u32| NonZeroU32::new(x.max(1)).unwrap();
    let (display, context, surface) = unsafe {
        let display = Display::new(dh, DisplayApiPreference::Egl)?;
        let config = display
            .find_configs(
                ConfigTemplateBuilder::new()
                    .with_alpha_size(8)
                    .with_transparency(true)
                    .build(),
            )?
            .next()
            .ok_or("no alpha EGL config")?;
        let context =
            display.create_context(&config, &ContextAttributesBuilder::new().build(Some(wh)))?;
        let surface = display.create_window_surface(
            &config,
            &SurfaceAttributesBuilder::<WindowSurface>::new().build(
                wh,
                nz(host.width),
                nz(host.height),
            ),
        )?;
        (display, context, surface)
    };
    let context = context.make_current(&surface)?;
    let gl = Arc::new(unsafe {
        glow::Context::from_loader_function(|s| {
            display.get_proc_address(&std::ffi::CString::new(s).unwrap())
        })
    });
    let mut painter = egui_glow::Painter::new(gl.clone(), "", None, false)?;
    let ctx = egui::Context::default();
    let mut app = crate::App::new(&ctx, &gl);
    app.set_overlay(true);
    let start = Instant::now();
    let mut size = [0, 0];
    let mut clipboard = None;
    let mut dirty = true;
    let mut deadline: Option<Instant> = Some(start);
    let mut last_regions = Vec::new();
    let mut frames = 0;
    let bench = std::env::args().any(|arg| arg == "--benchmark");
    let mut next_mode = None;
    while !host.exit && !app.quit {
        dirty |= queue.dispatch_pending(host)? > 0 && !host.input.events.is_empty();
        if let Some(cmd) = instance.poll_cmd() {
            match cmd {
                crate::InstanceCmd::Show => {
                    app.hidden = false;
                    dirty = true;
                }
                crate::InstanceCmd::SwitchMode(m) if m != crate::state::UiMode::Alive => {
                    app.prepare_handoff(m);
                    next_mode = Some(m);
                    break;
                }
                _ => {
                    app.hidden = false;
                    dirty = true;
                }
            }
        }
        let pixels = [
            host.width * host.scale as u32,
            host.height * host.scale as u32,
        ];
        if pixels != size {
            size = pixels;
            surface.resize(&context, nz(size[0]), nz(size[1]));
            host.layer.wl_surface().set_buffer_scale(host.scale);
            dirty = true;
        }
        if let Some((event, due)) = &mut host.repeat
            && Instant::now() >= *due
        {
            *due = Instant::now() + std::time::Duration::from_millis(35);
            let event = event.clone();
            host.key(event, true);
            dirty = true;
        }
        let due_now = deadline.is_some_and(|dl| Instant::now() >= dl);
        if dirty || due_now {
            frames += 1;
            host.input.time = Some(start.elapsed().as_secs_f64());
            host.input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(host.width as f32, host.height as f32),
            ));
            host.input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(host.scale as f32);
            host.input.focused = host.keyboard_focus;
            let out = ctx.run(host.input.take(), |ctx| app.ui(ctx));
            if let Some(m) = app.switch_mode.take()
                && m != crate::state::UiMode::Alive
            {
                app.prepare_handoff(m);
                next_mode = Some(m);
                break;
            }
            handle_clipboard(&mut app, &mut clipboard, out.platform_output.commands);
            update_input_regions(comp, host, &ctx, &mut app, &mut last_regions)?;
            let ppp = out.pixels_per_point;
            let shapes = ctx.tessellate(out.shapes, ppp);
            unsafe {
                gl.disable(glow::SCISSOR_TEST);
                gl.clear_color(0., 0., 0., 0.);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            painter.paint_and_update_textures(size, ppp, &shapes, &out.textures_delta);
            surface.swap_buffers(&context)?;
            if frames == 2 {
                #[cfg(target_env = "gnu")]
                unsafe {
                    libc::malloc_trim(0);
                }
            }
            dirty = false;
            let raw_delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            deadline = if raw_delay == std::time::Duration::MAX && !bench {
                // Alive Mode Auto-Sleep: 0 FPS, 0 wakeups/sec!
                #[cfg(target_env = "gnu")]
                unsafe {
                    libc::malloc_trim(0);
                }
                None
            } else {
                let ms = raw_delay.as_millis().min(3_600_000) as u64;
                Some(Instant::now() + std::time::Duration::from_millis(ms.max(12)))
            };
        }
        if let Some((_, due)) = host.repeat.as_ref() {
            deadline = Some(deadline.map_or(*due, |d| d.min(*due)));
        }
        poll_wayland(conn, queue, instance, deadline)?;
    }
    if bench {
        eprintln!(
            "[Alive/GL] {frames} frames in {:.2} seconds",
            start.elapsed().as_secs_f32()
        );
    }
    drop(clipboard);
    painter.destroy();
    Ok(next_mode)
}
