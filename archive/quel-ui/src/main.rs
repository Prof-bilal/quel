mod app;
mod board;
mod channels;
mod dashboard;
mod design;
mod mascot;
mod mascot_cpu;
mod state;
#[cfg(target_os = "linux")]
mod sw_paint;
mod taste;
mod vault;
#[cfg(target_os = "linux")]
mod wayland;

use app::App;
use state::UiMode;

#[cfg(target_os = "linux")]
pub enum InstanceCmd {
    Show,
    SwitchMode(UiMode),
}

#[cfg(target_os = "linux")]
pub struct Instance(pub std::os::unix::net::UnixDatagram);

#[cfg(target_os = "linux")]
impl Instance {
    fn from_inherited_fd() -> Option<Self> {
        use std::os::fd::FromRawFd;
        let fd_str =
            std::env::args().find_map(|a| a.strip_prefix("--instance-fd=").map(str::to_owned))?;
        let fd: i32 = fd_str.parse().ok()?;
        let s = unsafe { std::os::unix::net::UnixDatagram::from_raw_fd(fd) };
        let _ = s.set_nonblocking(true);
        Some(Self(s))
    }

    fn acquire(requested_mode: Option<UiMode>) -> Option<Self> {
        if let Some(inherited) = Self::from_inherited_fd() {
            return Some(inherited);
        }
        use std::os::{
            linux::net::SocketAddrExt,
            unix::net::{SocketAddr, UnixDatagram},
        };
        let name = format!(
            "quel-ui-{}-{}",
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_default(),
            std::env::var("WAYLAND_DISPLAY").unwrap_or_default()
        );
        let addr = SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        match UnixDatagram::bind_addr(&addr) {
            Ok(s) => {
                s.set_nonblocking(true).unwrap();
                Some(Self(s))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                let msg: &[u8] = match requested_mode {
                    Some(UiMode::Low) => b"mode:low",
                    Some(UiMode::Alive) => b"mode:alive",
                    None => b"show",
                };
                let _ = UnixDatagram::unbound().unwrap().send_to_addr(msg, &addr);
                None
            }
            Err(e) => panic!("{e}"),
        }
    }

    pub fn poll_cmd(&self) -> Option<InstanceCmd> {
        let mut buf = [0u8; 32];
        let n = self.0.recv(&mut buf).ok()?;
        match &buf[..n] {
            b"mode:low" => Some(InstanceCmd::SwitchMode(UiMode::Low)),
            b"mode:alive" => Some(InstanceCmd::SwitchMode(UiMode::Alive)),
            _ => Some(InstanceCmd::Show),
        }
    }
}

fn parse_mode_arg() -> Option<UiMode> {
    std::env::args().find_map(|a| match a.as_str() {
        "--mode=low" | "--low" => Some(UiMode::Low),
        "--mode=alive" | "--alive" => Some(UiMode::Alive),
        _ => None,
    })
}

#[cfg(target_os = "linux")]
fn respawn_in_mode(mode: UiMode, instance: Instance) -> ! {
    use std::os::{fd::AsRawFd, unix::process::CommandExt};
    let fd = instance.0.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
        }
    }
    let exe =
        std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("/proc/self/exe"));
    let mut args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| {
            !a.starts_with("--mode=")
                && a != "--low"
                && a != "--alive"
                && !a.starts_with("--instance-fd=")
                && a != "--restore-handoff"
        })
        .collect();
    args.push(match mode {
        UiMode::Low => "--mode=low".into(),
        UiMode::Alive => "--mode=alive".into(),
    });
    args.push(format!("--instance-fd={fd}"));
    args.push("--restore-handoff".into());
    let err = std::process::Command::new(exe).args(&args).exec();
    panic!("execve mode switch failed: {err}");
}

fn main() {
    let cli_mode = parse_mode_arg();
    let effective_mode = cli_mode.unwrap_or_else(|| state::State::load().mode);

    #[cfg(target_os = "linux")]
    if !std::env::args().any(|a| a == "--windowed" || a == "--dashboard")
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
    {
        let Some(instance) = Instance::acquire(cli_mode) else {
            return;
        };
        match wayland::run(&instance, effective_mode) {
            Ok(Some(next_mode)) => respawn_in_mode(next_mode, instance),
            Ok(None) => return,
            Err(e) => eprintln!("Overlay unavailable: {e}. Opening window."),
        }
    }
    let use_dashboard = std::env::args().any(|a| a == "--dashboard");
    eframe::run_native(
        "Quel",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1240., 780.])
                .with_min_inner_size([760., 520.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            if use_dashboard {
                Ok(Box::new(dashboard::DashboardApp::new(
                    &cc.egui_ctx,
                    effective_mode,
                )))
            } else {
                let app = if effective_mode == UiMode::Low {
                    App::new_software(&cc.egui_ctx)
                } else {
                    App::new(&cc.egui_ctx, cc.gl.as_ref().unwrap())
                };
                Ok(Box::new(app))
            }
        }),
    )
    .unwrap();
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.ui(ctx);
        if let Some(next_mode) = self.switch_mode.take() {
            self.apply_mode_inline(ctx, next_mode);
        }
        if self.quit || self.hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
