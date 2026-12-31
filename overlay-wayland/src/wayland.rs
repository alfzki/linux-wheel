use crate::ipc::{query_hyprland_cursor_local, UiState};
use crate::renderer::{pixmap_to_wayland_argb8888, WheelRenderer, WHEEL_SIZE};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::os::unix::io::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, QueueHandle,
};

#[derive(Debug, Clone, Copy)]
pub struct OverlayOptions {
    pub preview_xdg: bool,
    pub follow_cursor: bool,
    pub forced_scale: Option<u32>,
}

enum ActiveSurface {
    Layer(LayerSurface),
    Xdg(Window),
}

impl ActiveSurface {
    fn wl_surface(&self) -> &wl_surface::WlSurface {
        match self {
            ActiveSurface::Layer(l) => l.wl_surface(),
            ActiveSurface::Xdg(w) => w.wl_surface(),
        }
    }
}

struct OverlayApp {
    registry_state: RegistryState,
    output_state: OutputState,
    compositor: CompositorState,
    shm: Shm,
    layer_shell: Option<LayerShell>,
    xdg_shell: Option<XdgShell>,
    pool: SlotPool,
    renderer: WheelRenderer,
    options: OverlayOptions,

    shared_state: Arc<Mutex<UiState>>,
    last_state: UiState,
    active_surface: Option<ActiveSurface>,
    configured: bool,
    scale: u32,
    running: Arc<AtomicBool>,
}

impl OverlayApp {
    fn sync_state_from_ipc(&mut self, qh: &QueueHandle<Self>) {
        let next = match self.shared_state.lock() {
            Ok(g) => g.clone(),
            Err(_) => return,
        };

        let should_show = next.visible && !next.tools.is_empty();
        let was_showing = self.active_surface.is_some();
        self.last_state = next;

        if should_show {
            if !was_showing {
                self.create_surface(qh);
            } else if self.configured {
                self.draw_current();
            }
        } else if was_showing {
            self.destroy_surface();
        }
    }

    fn create_surface(&mut self, qh: &QueueHandle<Self>) {
        let wl_surface = self.compositor.create_surface(qh);
        let scale = self.options.forced_scale.unwrap_or(self.scale).clamp(1, 4);
        wl_surface.set_buffer_scale(scale as i32);

        if let Some(ref layer_shell) = self.layer_shell {
            // Empty input region makes the layer completely click-through
            if let Ok(empty_region) = Region::new(&self.compositor) {
                wl_surface.set_input_region(Some(empty_region.wl_region()));
            }

            let layer = layer_shell.create_layer_surface(
                qh,
                wl_surface,
                Layer::Overlay,
                Some("linux-wheel-overlay"),
                None,
            );
            layer.set_size(WHEEL_SIZE, WHEEL_SIZE);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.set_exclusive_zone(-1);

            if self.options.follow_cursor {
                if let Some((cx, cy, mw, mh)) = query_hyprland_cursor_local() {
                    let margin = 20;
                    let half = (WHEEL_SIZE as i32) / 2;
                    let max_x = (mw - WHEEL_SIZE as i32 - margin).max(margin);
                    let max_y = (mh - WHEEL_SIZE as i32 - margin).max(margin);
                    let left = (cx - half).clamp(margin, max_x);
                    let top = (cy - half).clamp(margin, max_y);
                    layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                    layer.set_margin(top, 0, 0, left);
                } else {
                    layer.set_anchor(Anchor::empty());
                }
            } else {
                // No anchors = centered on active output per wlr-layer-shell spec
                layer.set_anchor(Anchor::empty());
            }

            layer.commit();
            self.configured = false;
            self.active_surface = Some(ActiveSurface::Layer(layer));
        } else if let Some(ref xdg_shell) = self.xdg_shell {
            let window = xdg_shell.create_window(wl_surface, WindowDecorations::None, qh);
            window.set_title("Linux Wheel Overlay (Preview)");
            window.set_app_id("dev.linuxwheel.Overlay");
            window.set_min_size(Some((WHEEL_SIZE, WHEEL_SIZE)));
            window.set_max_size(Some((WHEEL_SIZE, WHEEL_SIZE)));
            window.commit();
            self.configured = false;
            self.active_surface = Some(ActiveSurface::Xdg(window));
        }
    }

    fn destroy_surface(&mut self) {
        self.active_surface = None;
        self.configured = false;
    }

    fn draw_current(&mut self) {
        let Some(ref surface_holder) = self.active_surface else {
            return;
        };
        let scale = self.options.forced_scale.unwrap_or(self.scale).clamp(1, 4);
        let pixmap = self.renderer.render(&self.last_state, scale);
        let width = pixmap.width() as i32;
        let height = pixmap.height() as i32;
        let stride = width * 4;

        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width, height, stride, wl_shm::Format::Argb8888)
        else {
            eprintln!("[overlay] Failed to allocate Wayland SHM buffer");
            return;
        };

        pixmap_to_wayland_argb8888(&pixmap, canvas);

        let wl_surface = surface_holder.wl_surface();
        wl_surface.set_buffer_scale(scale as i32);
        if buffer.attach_to(wl_surface).is_err() {
            eprintln!("[overlay] Failed to attach Wayland SHM buffer");
            return;
        }
        wl_surface.damage_buffer(0, 0, width, height);
        wl_surface.commit();
    }
}

pub fn run_wayland_overlay(
    shared_state: Arc<Mutex<UiState>>,
    wake_read_fd: RawFd,
    running: Arc<AtomicBool>,
    options: OverlayOptions,
) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("Failed to connect to Wayland display: {e}"))?;

    let (globals, mut event_queue) = registry_queue_init::<OverlayApp>(&conn)
        .map_err(|e| format!("Failed to initialize Wayland registry: {e}"))?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor not available: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm not available: {e}"))?;

    let layer_shell = if options.preview_xdg {
        None
    } else {
        LayerShell::bind(&globals, &qh).ok()
    };

    let xdg_shell = if layer_shell.is_none() {
        XdgShell::bind(&globals, &qh).ok()
    } else {
        None
    };

    if layer_shell.is_some() {
        eprintln!(
            "[overlay] Using wlr-layer-shell (native Overlay layer, zero focus stealing, click-through)"
        );
    } else if options.preview_xdg && xdg_shell.is_some() {
        eprintln!(
            "[overlay] Running in --preview mode using standard xdg-shell window (for testing on GNOME)"
        );
    } else {
        return Err(
            "This Wayland compositor does not support wlr-layer-shell (e.g. GNOME Shell).\n\
             • On GNOME: enable the native GNOME Shell Extension (`gnome-extensions enable linux-wheel@local`).\n\
             • To test this pure-Rust renderer on GNOME anyway, run with `--preview` or `--render-png <file>`."
                .to_string(),
        );
    }

    let initial_pool_bytes = (WHEEL_SIZE * WHEEL_SIZE * 4 * 16) as usize;
    let pool = SlotPool::new(initial_pool_bytes, &shm)
        .map_err(|e| format!("Failed to create Wayland SHM pool: {e}"))?;

    let mut app = OverlayApp {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        shm,
        layer_shell,
        xdg_shell,
        pool,
        renderer: WheelRenderer::new(),
        options,
        shared_state,
        last_state: UiState::default(),
        active_surface: None,
        configured: false,
        scale: 1,
        running: Arc::clone(&running),
    };

    // Initial roundtrip to receive outputs and scale factors
    event_queue
        .roundtrip(&mut app)
        .map_err(|e| format!("Wayland initial roundtrip failed: {e}"))?;

    app.sync_state_from_ipc(&qh);

    while running.load(Ordering::SeqCst) {
        if let Err(err) = event_queue.dispatch_pending(&mut app) {
            return Err(format!("Wayland dispatch error: {err}"));
        }
        if let Err(err) = event_queue.flush() {
            return Err(format!("Wayland flush error: {err}"));
        }

        if let Some(guard) = event_queue.prepare_read() {
            let wl_fd = guard.connection_fd().as_raw_fd();
            let mut pfds = [
                libc::pollfd {
                    fd: wl_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake_read_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];

            let ret = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 250) };
            if ret < 0 {
                drop(guard);
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(format!("poll error: {err}"));
            }

            if ret > 0 && (pfds[0].revents & libc::POLLIN) != 0 {
                if let Err(err) = guard.read() {
                    return Err(format!("Wayland read error: {err}"));
                }
            } else {
                drop(guard);
            }

            if ret > 0 && (pfds[1].revents & libc::POLLIN) != 0 {
                drain_pipe(wake_read_fd);
                app.sync_state_from_ipc(&qh);
            }
        } else {
            // Pending events already in queue; dispatch next loop iteration
            let _ = event_queue.dispatch_pending(&mut app);
        }
    }

    Ok(())
}

fn drain_pipe(fd: RawFd) {
    let mut buf = [0u8; 64];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

impl CompositorHandler for OverlayApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        let clamped = new_factor.clamp(1, 4) as u32;
        if clamped != self.scale {
            self.scale = clamped;
            if self.configured && self.active_surface.is_some() {
                self.draw_current();
            }
        }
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
        output: &wl_output::WlOutput,
    ) {
        if let Some(info) = self.output_state.info(output) {
            let clamped = info.scale_factor.clamp(1, 4) as u32;
            if clamped != self.scale {
                self.scale = clamped;
                if self.configured && self.active_surface.is_some() {
                    self.draw_current();
                }
            }
        }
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

impl OutputHandler for OverlayApp {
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

impl LayerShellHandler for OverlayApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.destroy_surface();
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        _configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.configured = true;
        self.draw_current();
    }
}

impl WindowHandler for OverlayApp {
    fn request_close(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _window: &Window) {
        self.destroy_surface();
        self.running.store(false, Ordering::SeqCst);
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _window: &Window,
        _configure: WindowConfigure,
        _serial: u32,
    ) {
        self.configured = true;
        self.draw_current();
    }
}

impl ShmHandler for OverlayApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for OverlayApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }

    registry_handlers![OutputState];
}

delegate_compositor!(OverlayApp);
delegate_output!(OverlayApp);
delegate_shm!(OverlayApp);
delegate_layer!(OverlayApp);
delegate_xdg_shell!(OverlayApp);
delegate_xdg_window!(OverlayApp);
delegate_registry!(OverlayApp);
