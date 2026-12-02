//! Real-window regression and timing fixture for an isolated Wayland compositor.

#[cfg(target_os = "linux")]
mod linux {
    use gpui_de::{
        animation::{FrameClock, Timeline, TimelineDirection},
        desktop::wayland::{
            Anchor, KeyboardInteractivity, Layer, LayerShellOptions, PanelEdge, is_wayland,
            layer_shell_version, layer_surface_options, open_layer_window, panel_options,
            wallpaper_options,
        },
        file_watch::FileWatch,
        gpui::{AppContext, MouseButton, Size, Surface},
        prelude::*,
        shaders::preview::{PreviewProgram, PreviewRenderer, PreviewTarget, WindowPreview},
        widgets::{
            button::{Button, ButtonVariants},
            checkbox::Checkbox,
        },
    };
    #[cfg(gpui_de_scene_backdrop)]
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::{
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    struct ShellSurface {
        name: &'static str,
        version: u32,
        last_geometry: Option<(Size<Pixels>, f32)>,
    }

    impl Render for ShellSurface {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let geometry = (window.bounds().size, window.scale_factor());
            if self.last_geometry != Some(geometry)
                && let Some(display) = window.display(cx)
            {
                self.last_geometry = Some(geometry);
                println!(
                    "LAYER {} v{} {:?} scale={} display={:?}",
                    self.name,
                    self.version,
                    geometry.0,
                    geometry.1,
                    display.id()
                );
            }
            let color = if self.name == "panel" {
                0x304c70
            } else {
                0x172638
            };
            div().size_full().bg(rgb(color)).child(self.name)
        }
    }

    struct KeyboardLayer(FocusHandle);

    impl Render for KeyboardLayer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let focus = self.0.clone();
            div()
                .id("on-demand")
                .size_full()
                .track_focus(&self.0)
                .bg(rgb(0x3d4863))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    focus.focus(window, cx);
                    println!("LAYER_INPUT pointer");
                })
                .on_key_down(|event, _, _| println!("LAYER_INPUT key {}", event.keystroke.key))
                .child("On-demand keyboard")
        }
    }

    struct Live {
        focus: FocusHandle,
        checked: bool,
        count: u32,
        clock: FrameClock,
        timeline: Timeline,
        frames: Vec<Instant>,
        renderer: PreviewRenderer,
        program: PreviewProgram,
        target: PreviewTarget,
        presentation: WindowPreview,
        _watcher: FileWatch,
        #[cfg(gpui_de_scene_backdrop)]
        lens: gpui_de::effects::SceneLiquidGlass,
        #[cfg(gpui_de_scene_backdrop)]
        probe: BackdropProbe,
    }

    impl Live {
        fn new(window: &mut Window, cx: &mut Context<Self>, path: PathBuf) -> anyhow::Result<Self> {
            let focus = cx.focus_handle();
            let initial_focus = focus.clone();
            window.on_next_frame(move |window, cx| {
                if window.focused(cx).is_none() {
                    initial_focus.focus(window, cx);
                }
            });
            let (events, receive) = async_channel::bounded(1);
            let watcher = FileWatch::new(&path, move |event| match event {
                Ok(()) => drop(events.try_send(())),
                Err(error) => eprintln!("watch error: {error}"),
            })?;
            let path = watcher.path().to_owned();
            let renderer = PreviewRenderer::from_window(window)?;
            let (program, target, presentation) = pollster::block_on(async {
                let text = std::fs::read_to_string(&path)?;
                let program = PreviewProgram::new(&renderer, &text, "main").await?;
                let target = renderer.create_target(320, 144).await?;
                let presentation = WindowPreview::new(&renderer, &target).await?;
                renderer.draw(program.pipeline(), &[], &target).await?;
                presentation.update(&renderer).await?;
                Ok::<_, anyhow::Error>((program, target, presentation))
            })?;
            cx.spawn(async move |view, cx| {
                while receive.recv().await.is_ok() {
                    if view
                        .update(cx, |view, cx| match view.reload(&path) {
                            Ok(true) => {
                                println!("SHADER_RELOADED");
                                cx.notify();
                            }
                            Ok(false) => {}
                            Err(error) => eprintln!("SHADER_ERROR {error}"),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Ok(Self {
                focus,
                checked: false,
                count: 0,
                clock: FrameClock::default(),
                timeline: Timeline::new(Duration::from_secs(2)),
                frames: Vec::new(),
                renderer,
                program,
                target,
                presentation,
                _watcher: watcher,
                #[cfg(gpui_de_scene_backdrop)]
                lens: gpui_de::effects::SceneLiquidGlass::new(),
                #[cfg(gpui_de_scene_backdrop)]
                probe: BackdropProbe::new(cx),
            })
        }

        fn reload(&mut self, path: &Path) -> anyhow::Result<bool> {
            pollster::block_on(async {
                if !self.program.reload(&self.renderer, path).await? {
                    return Ok(false);
                }
                self.renderer
                    .draw(self.program.pipeline(), &[], &self.target)
                    .await?;
                self.presentation.update(&self.renderer).await?;
                Ok(true)
            })
        }

        fn present(&self, window: &Window) -> Surface {
            self.presentation.surface(window).expect("preview surface")
        }

        fn record_frame(&mut self, window: &Window) {
            let was_playing = self.timeline.is_playing();
            self.clock.render_timeline(window, &mut self.timeline);
            if was_playing {
                self.frames.push(Instant::now());
                if !self.timeline.is_playing() {
                    let mut milliseconds: Vec<_> = self
                        .frames
                        .windows(2)
                        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.)
                        .collect();
                    milliseconds.sort_by(f64::total_cmp);
                    if let Some(&max) = milliseconds.last() {
                        let last = milliseconds.len() - 1;
                        println!(
                            "FRAMES n={} p50_ms={:.2} p95_ms={:.2} max_ms={max:.2}",
                            milliseconds.len(),
                            milliseconds[last / 2],
                            milliseconds[last * 95 / 100],
                        );
                    }
                }
            }
        }
    }

    impl Render for Live {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.record_frame(window);
            let preview = self.present(window).size_full();
            let optics = div()
                .relative()
                .h(px(144.))
                .w(px(320.))
                .overflow_hidden()
                .bg(rgb(0xaf2034))
                .child(
                    div()
                        .absolute()
                        .left(px(160.))
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .bg(rgb(0x39a66c)),
                );
            #[cfg(gpui_de_scene_backdrop)]
            let optics = {
                let lens = self.lens.clone();
                let probe = self.probe.clone();
                optics
                    .child(
                        gpui_de::gpui::canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                lens.paint(
                                    window,
                                    bounds,
                                    gpui_de::effects::LiquidGlassStyle {
                                        radius: 12.,
                                        blur: 14.,
                                        refraction: 18.,
                                        highlight: 0.,
                                        tint: [0.; 4],
                                    },
                                )
                                .expect("valid live optics");
                            },
                        )
                        .absolute()
                        .left(px(155.))
                        .top(px(20.))
                        .w(px(132.))
                        .h(px(100.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(200.))
                            .top(px(67.))
                            .size(px(10.))
                            .bg(rgb(0xe4e0d8)),
                    )
                    .child(
                        gpui_de::gpui::canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| probe.paint(window, bounds),
                        )
                        .absolute()
                        .inset_0(),
                    )
            };
            div()
                .id("validation")
                .tab_group()
                .track_focus(&self.focus)
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(optics)
                        .child(div().w(px(320.)).h(px(144.)).child(preview)),
                )
                .child(
                    Checkbox::new("armed")
                        .label("Validation checkbox")
                        .checked(self.checked)
                        .on_click(cx.listener(|view, checked, _, cx| {
                            view.checked = *checked;
                            println!("CHECKED {checked}");
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("animate")
                        .primary()
                        .label(format!("Animate ({})", self.count))
                        .on_click(cx.listener(|view, _, window, cx| {
                            let input = Instant::now();
                            view.count += 1;
                            view.frames.clear();
                            view.timeline.seek(Duration::ZERO);
                            view.timeline.play(TimelineDirection::Forward);
                            view.clock.reset();
                            println!("ACTIVATED {}", view.count);
                            window.on_next_frame(move |_, _| {
                                println!(
                                    "HANDLER_TO_FRAME_MS {:.2}",
                                    input.elapsed().as_secs_f64() * 1000.
                                );
                            });
                            cx.notify();
                        })),
                )
                .child(
                    div().w(px(300.)).h(px(10.)).bg(rgb(0x314259)).child(
                        div()
                            .h_full()
                            .w(px(300. * self.timeline.progress()))
                            .bg(rgb(0x52bdbe)),
                    ),
                )
        }
    }

    #[cfg(gpui_de_scene_backdrop)]
    #[derive(Clone)]
    struct BackdropProbe {
        queued: Arc<AtomicBool>,
        readback: async_channel::Sender<(
            gpui_de::shaders::preview::wgpu::Device,
            gpui_de::shaders::preview::wgpu::Buffer,
            gpui_de::shaders::preview::wgpu::TextureFormat,
        )>,
    }

    #[cfg(gpui_de_scene_backdrop)]
    impl BackdropProbe {
        fn new(cx: &mut Context<Live>) -> Self {
            use gpui_de::shaders::preview::wgpu;

            let (readback, receiver) =
                async_channel::bounded::<(wgpu::Device, wgpu::Buffer, wgpu::TextureFormat)>(1);
            cx.spawn(async move |_, _| {
                if let Ok((device, buffer, format)) = receiver.recv().await {
                    let slice = buffer.slice(..);
                    let (send, receive) = std::sync::mpsc::channel();
                    slice.map_async(wgpu::MapMode::Read, move |result| {
                        let _ = send.send(result);
                    });
                    device
                        .poll(wgpu::PollType::wait_indefinitely())
                        .expect("wait for scene probe");
                    receive
                        .recv()
                        .expect("scene probe completion")
                        .expect("read scene probe");
                    let pixels = slice.get_mapped_range();
                    let red = if matches!(
                        format,
                        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
                    ) {
                        2
                    } else {
                        0
                    };
                    let inside = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
                    let foreground = inside * 2;
                    let blue = 2 - red;
                    println!(
                        "BACKDROP_PIXELS outside={:?} inside={:?} foreground={:?} format={format:?}",
                        &pixels[..4],
                        &pixels[inside..inside + 4],
                        &pixels[foreground..foreground + 4],
                    );
                    assert!(pixels[red] > pixels[1], "outside pixel should remain red");
                    assert!(
                        pixels[inside + 1] > pixels[inside + red],
                        "the left red edge should refract the neighboring green"
                    );
                    assert!(
                        pixels[inside + red] > 57 && pixels[inside + 1] < 166,
                        "blur should mix red and green rather than only sampling the green"
                    );
                    assert_eq!(
                        [pixels[foreground + red], pixels[foreground + 1], pixels[foreground + blue]],
                        [0xe4, 0xe0, 0xd8],
                        "later foreground paint should stay crisp"
                    );
                }
            })
            .detach();
            Self {
                readback,
                queued: Arc::new(AtomicBool::new(false)),
            }
        }

        fn paint(self, window: &mut Window, bounds: Bounds<Pixels>) {
            use gpui_de::{effects::paint_scene_backdrop, shaders::preview::wgpu};

            if self.queued.load(Ordering::Relaxed) {
                return;
            }
            paint_scene_backdrop(
                window,
                bounds,
                move |device, encoder, backdrop, _, surface| {
                    if self.queued.swap(true, Ordering::Relaxed) {
                        return;
                    }
                    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
                    let texture = backdrop.texture();
                    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("live scene validation probe"),
                        size: u64::from(alignment) * 3,
                        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    let extent = wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    };
                    let bounds = surface.bounds;
                    let scale = bounds.size.width.0 / 320.;
                    for (sample, offset) in [(154., 0), (156., alignment), (205., alignment * 2)] {
                        let mut source = texture.as_image_copy();
                        source.origin.x = (bounds.origin.x.0 + sample * scale) as u32;
                        source.origin.y = (bounds.origin.y.0 + bounds.size.height.0 / 2.) as u32;
                        encoder.copy_texture_to_buffer(
                            source,
                            wgpu::TexelCopyBufferInfo {
                                buffer: &buffer,
                                layout: wgpu::TexelCopyBufferLayout {
                                    offset: u64::from(offset),
                                    bytes_per_row: Some(alignment),
                                    rows_per_image: Some(1),
                                },
                            },
                            extent,
                        );
                    }
                    let _ = self
                        .readback
                        .try_send((device.clone(), buffer, texture.format()));
                },
            );
        }
    }

    pub fn run() -> anyhow::Result<()> {
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .ok_or_else(|| anyhow::anyhow!("usage: live_validation <editable shader.wgsl>"))?;
        let version =
            layer_shell_version()?.ok_or_else(|| anyhow::anyhow!("Layer Shell is required"))?;
        gpui_de::application().run(move |cx| {
            assert!(is_wayland(cx));
            gpui_de::initialize(cx, ColorMode::Dark);
            for (role, options) in [
                (
                    "wallpaper",
                    wallpaper_options("gpui-de-validation-wallpaper"),
                ),
                (
                    "panel",
                    panel_options("gpui-de-validation-panel", PanelEdge::Top, px(32.)).unwrap(),
                ),
            ] {
                open_layer_window(options, cx, |window, cx| {
                    if role == "wallpaper" {
                        window.set_input_region(Some(&[]));
                    }
                    cx.new(|_| ShellSurface {
                        name: role,
                        version,
                        last_geometry: None,
                    })
                })
                .expect("open validation layer");
            }
            let layer = LayerShellOptions::default()
                .namespace("gpui-de-validation-keyboard")
                .layer(Layer::Overlay)
                .anchor(Anchor::BOTTOM | Anchor::RIGHT)
                .keyboard_interactivity(KeyboardInteractivity::OnDemand);
            let mut options = layer_surface_options(layer, size(px(190.), px(40.))).unwrap();
            options.display_id = cx.primary_display().map(|display| display.id());
            open_layer_window(options, cx, |_, cx| {
                cx.new(|cx| KeyboardLayer(cx.focus_handle()))
            })
            .expect("open on-demand keyboard layer");
            let options = LaunchOptions::new("GPUI-DE live validation").size(760., 500.);
            gpui_de::open_window(&options, cx, |window, cx| {
                window.on_next_frame(|_, _| println!("WINDOW_READY"));
                cx.new(|cx| Live::new(window, cx, path).expect("initialize live validation view"))
            })
            .expect("open validation window");
            cx.activate(true);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
        });
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    linux::run()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("live_validation requires Linux Wayland and Layer Shell");
    std::process::ExitCode::FAILURE
}
