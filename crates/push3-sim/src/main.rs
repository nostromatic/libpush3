//! Interactive pure-Rust desktop Ableton Push 3 simulator (`REQ-LIB-052`).
//!
//! Runs the real `Push3Session` + `DisplayWireFrame` (`BGR565` + `XOR` wire codec) over
//! `SimulatorHandle`, then displays the unpacked `960x160` LCD and simulated 8x8 RGB pad grid
//! inside a native `winit` + `softbuffer` window — enabling full Push 3 UI development without
//! physical hardware connected.
//!
//! Keyboard Controls:
//! - `1` / `2` / `3`: Switch screens (`PARAMS` / `PATCH` / `SEQ`)
//! - `Up` / `Down`: Rotate Jog Wheel (scrolls module list)
//! - `Left` / `Right`: Turn Encoder 1 (modulates Cutoff & live scope frequency)
//! - `Space`: Step sequencer playhead
//! - `T`: Toggle toast notification overlay
//! - `Esc`: Close simulator

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use push3_core::constants::{DISPLAY_HEIGHT, DISPLAY_WIDTH};
use push3_core::{
    LedColor, PadCoord, Push3Button, Push3Encoder, Push3Event, Push3Session, SessionConfig,
    SimulatorHandle,
};
use push3_ui::demo::{DemoAppState, DemoPage};
use push3_ui::{Push3Canvas, Theme};
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const WINDOW_W: u32 = 1000;
const WINDOW_H: u32 = 340;
const LCD_ORIGIN_X: usize = 20;
const LCD_ORIGIN_Y: usize = 20;

struct Push3SimApp {
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    session: Push3Session,
    sim: SimulatorHandle,
    canvas: Push3Canvas,
    theme: Theme,
    state: DemoAppState,
    events_scratch: Vec<Push3Event>,
    last_tick: Instant,
    step_accum: f32,
}

impl Push3SimApp {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let (sim, display, midi) = SimulatorHandle::new_pair();
        let mut session =
            Push3Session::start(Box::new(display), Box::new(midi), SessionConfig::default())?;

        // Seed an inviting pad palette so the virtual 8x8 pad strip lights up immediately.
        let row_colors = [
            LedColor::CYAN,
            LedColor::ORANGE,
            LedColor::GREEN,
            LedColor::BLUE,
            LedColor::YELLOW,
            LedColor::RED,
            LedColor::CYAN,
            LedColor::WHITE,
        ];
        for row in 0..8u8 {
            for col in 0..8u8 {
                if let Some(pad) = PadCoord::new(row, col) {
                    let color = if (row + col) % 2 == 0 {
                        row_colors[usize::from(row)]
                    } else {
                        LedColor::OFF
                    };
                    session.leds_mut().set_pad(pad, color);
                }
            }
        }
        session.flush_leds()?;

        let mut canvas = Push3Canvas::new();
        let theme = Theme::default();
        let state = DemoAppState::default();
        state.render(&mut canvas, &theme);
        session.submit_rgba(canvas.rgba_bytes())?;

        Ok(Self {
            window: None,
            surface: None,
            session,
            sim,
            canvas,
            theme,
            state,
            events_scratch: Vec::with_capacity(32),
            last_tick: Instant::now(),
            step_accum: 0.0,
        })
    }

    fn process_events_and_animate(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;

        self.state.scope_phase = (self.state.scope_phase + dt * 4.5) % std::f32::consts::TAU;
        self.step_accum += dt;
        if self.step_accum >= 0.25 {
            self.step_accum -= 0.25;
            self.state.playhead = (self.state.playhead + 1) % 16;
        }

        self.events_scratch.clear();
        self.session.drain_events(&mut self.events_scratch);
        for ev in &self.events_scratch {
            match *ev {
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(0),
                    pressed: true,
                } => self.state.page = DemoPage::ParameterBank,
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(1),
                    pressed: true,
                } => self.state.page = DemoPage::ModuleBrowser,
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(2),
                    pressed: true,
                } => self.state.page = DemoPage::SequencerScope,
                Push3Event::JogWheelRotate { delta } => {
                    if delta > 0 {
                        self.state.browser_selected = (self.state.browser_selected + 1).min(5);
                    } else if delta < 0 {
                        self.state.browser_selected = self.state.browser_selected.saturating_sub(1);
                    }
                }
                Push3Event::EncoderTurn {
                    encoder: Push3Encoder::Main(idx),
                    delta,
                } if usize::from(idx) < 8 => {
                    let slot = usize::from(idx);
                    self.state.dial_values[slot] =
                        (self.state.dial_values[slot] + f32::from(delta) * 0.03).clamp(0.0, 1.0);
                }
                _ => {}
            }
        }

        self.state.render(&mut self.canvas, &self.theme);
        let _ = self.session.submit_rgba(self.canvas.rgba_bytes());
    }

    fn blit_to_window(&mut self) {
        let Some(ref window) = self.window else {
            return;
        };
        let Some(ref mut surface) = self.surface else {
            return;
        };

        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };

        // Dark anodized Push 3 chassis backdrop
        buffer.fill(0x0012_1418);

        let win_w = width.get() as usize;
        let win_h = height.get() as usize;

        // Draw 2px bezel around the 960x160 LCD
        draw_rect(
            &mut buffer,
            win_w,
            win_h,
            LCD_ORIGIN_X.saturating_sub(2),
            LCD_ORIGIN_Y.saturating_sub(2),
            DISPLAY_WIDTH + 4,
            DISPLAY_HEIGHT + 4,
            0x002E_343E,
        );

        // Blit the wire-decoded 960x160 RGBA frame straight from SimulatorHandle
        let lcd = self.sim.snapshot_lcd_rgba();
        for y in 0..DISPLAY_HEIGHT {
            let dst_y = LCD_ORIGIN_Y + y;
            if dst_y >= win_h {
                break;
            }
            for x in 0..DISPLAY_WIDTH {
                let dst_x = LCD_ORIGIN_X + x;
                if dst_x >= win_w {
                    break;
                }
                let idx = (y * DISPLAY_WIDTH + x) * 4;
                let r = u32::from(lcd[idx]);
                let g = u32::from(lcd[idx + 1]);
                let b = u32::from(lcd[idx + 2]);
                buffer[dst_y * win_w + dst_x] = (r << 16) | (g << 8) | b;
            }
        }

        // Render simulated 8x8 RGB pad LED grid below the LCD
        let pad_base_y = LCD_ORIGIN_Y + DISPLAY_HEIGHT + 22;
        let pad_w = 110;
        let pad_h = 12;
        let pad_gap_x = 11;
        let pad_gap_y = 4;
        for row in 0..8u8 {
            let visual_row = usize::from(7 - row);
            for col in 0..8u8 {
                if let Some(pad) = PadCoord::new(row, col) {
                    let led = self.sim.pad_led(pad);
                    let px = LCD_ORIGIN_X + usize::from(col) * (pad_w + pad_gap_x);
                    let py = pad_base_y + visual_row * (pad_h + pad_gap_y);
                    draw_rect(
                        &mut buffer,
                        win_w,
                        win_h,
                        px,
                        py,
                        pad_w,
                        pad_h,
                        palette_index_to_xrgb(led.index),
                    );
                }
            }
        }

        let _ = buffer.present();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(
    buf: &mut [u32],
    buf_w: usize,
    buf_h: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: u32,
) {
    let x_end = (x + w).min(buf_w);
    let y_end = (y + h).min(buf_h);
    for row in y..y_end {
        let start = row * buf_w + x.min(buf_w);
        let end = row * buf_w + x_end;
        if start < end {
            buf[start..end].fill(color);
        }
    }
}

const fn palette_index_to_xrgb(index: u8) -> u32 {
    match index {
        0 => 0x001E_2229,
        1..=4 => 0x00A8_ADB8,
        5..=8 => 0x00F2_4B4B,
        9..=12 => 0x00F7_941D,
        13..=16 => 0x00F2_D94E,
        17..=24 => 0x0048_DC78,
        25..=36 => 0x0033_C4FF,
        37..=48 => 0x004A_80F0,
        49..=64 => 0x00B8_66F0,
        122..=127 => 0x00F2_F5FA,
        _ => 0x0066_7080,
    }
}

impl ApplicationHandler for Push3SimApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("libpush3 Simulator — [1/2/3] Page  [Up/Down] Jog  [Left/Right] Enc1  [T] Toast  [Esc] Quit")
                .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H))
                .with_resizable(false);
            if let Ok(win) = event_loop.create_window(attrs) {
                let rc_win = Rc::new(win);
                if let Ok(context) = Context::new(rc_win.clone())
                    && let Ok(surface) = Surface::new(&context, rc_win.clone())
                {
                    self.surface = Some(surface);
                }
                self.window = Some(rc_win);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::Escape => event_loop.exit(),
                        KeyCode::Digit1 => {
                            self.sim.inject_button(Push3Button::UpperDisplay(0), true);
                        }
                        KeyCode::Digit2 => {
                            self.sim.inject_button(Push3Button::UpperDisplay(1), true);
                        }
                        KeyCode::Digit3 => {
                            self.sim.inject_button(Push3Button::UpperDisplay(2), true);
                        }
                        KeyCode::ArrowUp => {
                            self.sim
                                .inject_event(&Push3Event::JogWheelRotate { delta: -1 });
                        }
                        KeyCode::ArrowDown => {
                            self.sim
                                .inject_event(&Push3Event::JogWheelRotate { delta: 1 });
                        }
                        KeyCode::ArrowLeft => {
                            self.sim.inject_event(&Push3Event::EncoderTurn {
                                encoder: Push3Encoder::Main(0),
                                delta: -2,
                            });
                        }
                        KeyCode::ArrowRight => {
                            self.sim.inject_event(&Push3Event::EncoderTurn {
                                encoder: Push3Encoder::Main(0),
                                delta: 2,
                            });
                        }
                        KeyCode::Space => {
                            self.state.playhead = (self.state.playhead + 1) % 16;
                        }
                        KeyCode::KeyT => {
                            self.state.toast = if self.state.toast.is_some() {
                                None
                            } else {
                                Some((
                                    "LIBPUSH3 SIMULATOR".to_string(),
                                    "960x160 BGR565+XOR wire pipeline active at 60 fps".to_string(),
                                ))
                            };
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.process_events_and_animate();
                self.blit_to_window();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(16),
        ));
        if let Some(ref window) = self.window {
            window.request_redraw();
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = Push3SimApp::new()?;
    event_loop.run_app(&mut app)?;
    Ok(())
}
