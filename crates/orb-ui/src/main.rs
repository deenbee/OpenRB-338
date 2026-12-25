//! `OpenRB-338`: the panel window, wired to the real-time player (task-045). The binary has this
//! name (crate `orb-ui`) because the macOS Dock and Activity Monitor show the executable's name.
//!
//! ```text
//! OpenRB-338 [SONG]
//! ```
//! `--help` shows only this. The options below are for developers, tests and screenshots
//! (task-137): hidden from `--help` and the usage text, but they all work (docs/building.md,
//! "OpenRB-338 developer options"):
//!
//! ```text
//! --demo  --size WxH  --ppp S  --browse open|save|export|mod  --about  --info
//! --screenshot OUT.png  --play  --rack  --rack-back  --tracker
//! ```
//!
//! `--rack` starts with the Master Rack open, `--rack-back` with it turned to its back.
//!
//! `-h` is `--help`; an argument `-psn_...` (Finder on old macOS) is ignored; a bad option prints
//! the usage and exits 2.
//!
//! With a song it opens that song, with the mod it names (looked up in the Mods folder of the
//! settings, `ORB_MOD_DIR`, or the default places of `orb render`); without one the panel starts on
//! a new empty song. The menu bar (task-047, docs/ui_spec.md section 18) opens, saves and exports
//! songs, chooses the mod and sets the Vintage flag and the keyboard mode. The drum machines play
//! the built-in kit "Standard ReBirth", the standard mod orb embeds (`assets/Standard.rbm`), or
//! the song's mod laid over it. `--demo`
//! starts the panel in a lively state with no player (a picture). The window starts maximized;
//! `--size` opens it, not maximized, with that inner size of the panel in points (624x510 is
//! the native size; the window is as high as the menu bar more, for screenshots), `--ppp`
//! overrides the pixel density. `--screenshot` saves the window to a PNG after a few frames and
//! quits. Ctrl/Cmd+O opens the in-app file browser (task-046) to open a song, Ctrl/Cmd+S saves;
//! `--about` starts with the About window open (for screenshots, task-115), `--info` with File >
//! Info's Song Information window (task-117), `--ai-song` with File > AI Song (task-232; with
//! `--ai-idea TEXT` the idea typed and the prompt generated, with `--ai-answer FILE` that file
//! imported). `--play` presses Play once the song is open (CPU
//! measurements, task-153).
//! `--browse MODE` starts with the browser open for a mode. The browser's folders are kept in the
//! settings file (`OpenRB-338/ui.toml` in the configuration folder, or `$ORB_UI_CONFIG`).

// The Windows release build is a GUI-subsystem program: no console window opens behind the
// panel (task-111). `orb` is not affected (this attribute is in the UI binary only). A debug
// build keeps the console, for `dbg!` and panics.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;

use eframe::egui;
use eframe::egui_wgpu::wgpu::Backends;
use eframe::egui_wgpu::{WgpuError, WgpuSetup, WgpuSetupCreateNew};
use orb_engine::tables::Tables;
use orb_ui::app::{App, Shot};
use orb_ui::browser::Mode;
use orb_ui::layout::{PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::MENU_H;
use orb_ui::model::Panel;
use orb_ui::session;
use orb_ui::settings::Settings;

/// The visible help: only the song. The developer options are hidden (task-137).
const USAGE: &str = "usage: OpenRB-338 [SONG]\n\
                     SONG is a ReBirth song (.rbs, RBS 4.x or ReBirth 1.x) to open";

/// The command line, parsed.
#[derive(Debug, PartialEq)]
struct Args {
    demo: bool,
    about: bool,
    info: bool,
    /// `--ai-song [--ai-idea TEXT] [--ai-answer FILE]`: start with File > AI Song open, with
    /// that idea (the prompt generated) and that answer file (imported), for screenshots.
    ai_song: bool,
    ai_idea: Option<String>,
    ai_answer: Option<PathBuf>,
    /// `--play`: press Play once the song is open (CPU measurements, task-153).
    play: bool,
    /// `--rack` / `--rack-back`: start with the Master Rack open on its front (false) or its
    /// back (true), for screenshots.
    rack: Option<bool>,
    /// `--tracker`: start with ORB-TKR open, for screenshots.
    tracker: bool,
    size: [f32; 2],
    sized: bool,
    ppp: Option<f32>,
    shot: Option<PathBuf>,
    song: Option<PathBuf>,
    browse: Option<Mode>,
    debug_panic: Option<DebugPanic>,
}

/// Where `--debug-panic` panics on purpose (task-157): tests of the crash hook.
#[derive(Debug, PartialEq, Clone, Copy)]
enum DebugPanic {
    /// On the main thread at the start, before any window (runs with no display).
    Start,
    /// On the main thread, once the window is up.
    Window,
    /// On another thread, half a second after the window is up.
    Thread,
}

/// What the command line asks instead of running the app.
#[derive(Debug, PartialEq)]
enum Exit {
    /// `--help`: print the usage, exit 0.
    Help,
    /// A bad option or value: print the usage, exit 2.
    Bad,
}

/// Parses the arguments after the program name. `-psn_...` (Finder on old macOS) is ignored.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, Exit> {
    let mut r = Args {
        demo: false,
        about: false,
        info: false,
        ai_song: false,
        ai_idea: None,
        ai_answer: None,
        play: false,
        rack: None,
        tracker: false,
        size: [PANEL_W, PANEL_H],
        sized: false,
        ppp: None,
        shot: None,
        song: None,
        browse: None,
        debug_panic: None,
    };
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => return Err(Exit::Help),
            "--demo" => r.demo = true,
            "--about" => r.about = true,
            "--info" => r.info = true,
            "--ai-song" => r.ai_song = true,
            "--ai-idea" => r.ai_idea = Some(args.next().ok_or(Exit::Bad)?),
            "--ai-answer" => r.ai_answer = Some(args.next().ok_or(Exit::Bad)?.into()),
            "--play" => r.play = true,
            "--rack" => r.rack = Some(false),
            "--rack-back" => r.rack = Some(true),
            "--tracker" => r.tracker = true,
            "--debug-panic" => r.debug_panic = Some(DebugPanic::Start),
            "--debug-panic-window" => r.debug_panic = Some(DebugPanic::Window),
            "--debug-panic-thread" => r.debug_panic = Some(DebugPanic::Thread),
            "--size" => {
                let v = args.next().ok_or(Exit::Bad)?;
                let (w, h) = v.split_once('x').ok_or(Exit::Bad)?;
                r.size = [
                    w.parse().map_err(|_| Exit::Bad)?,
                    h.parse().map_err(|_| Exit::Bad)?,
                ];
                r.sized = true;
            }
            "--ppp" => r.ppp = Some(args.next().and_then(|v| v.parse().ok()).ok_or(Exit::Bad)?),
            "--screenshot" => r.shot = Some(args.next().ok_or(Exit::Bad)?.into()),
            "--browse" => {
                r.browse = Some(match args.next().as_deref() {
                    Some("open") => Mode::OpenSong,
                    Some("save") => Mode::SaveSong,
                    Some("export") => Mode::Export,
                    Some("mod") => Mode::ChooseMod,
                    _ => return Err(Exit::Bad),
                })
            }
            s if s.starts_with("-psn_") => {}
            s if !s.starts_with('-') && r.song.is_none() => r.song = Some(s.into()),
            _ => return Err(Exit::Bad),
        }
    }
    Ok(r)
}

fn usage(e: Exit) -> ! {
    match e {
        Exit::Help => {
            println!("{USAGE}");
            std::process::exit(0);
        }
        Exit::Bad => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

/// Gives a GUI-subsystem process the console of the program that started it (task-111).
///
/// Such a process has no console, so `eprintln!` (the usage text, a song that does not open, the
/// audio error) goes nowhere. When it is started from `cmd` or PowerShell, this attaches to that
/// console and points the standard output and error at it, unless they were redirected (a file
/// or a pipe stays as it is). Started from the Start menu or Explorer there is no parent
/// console and nothing happens. What stays lost: `cmd` does not wait for a GUI program, so the
/// prompt comes back at once and the text appears over it; `start /wait OpenRB-338.exe` waits.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    use std::fs::OpenOptions;
    use std::os::windows::io::IntoRawHandle;

    type Handle = *mut core::ffi::c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(std_handle: u32) -> Handle;
        fn SetStdHandle(std_handle: u32, handle: Handle) -> i32;
    }
    // SAFETY: plain Win32 calls; the handle given to SetStdHandle is leaked on purpose, it must
    // live as long as the process.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let h = GetStdHandle(id);
            // none (null) or invalid (-1): not redirected, so use the console
            if (h.is_null() || h as isize == -1)
                && let Ok(f) = OpenOptions::new().write(true).open("CONOUT$")
            {
                SetStdHandle(id, f.into_raw_handle());
            }
        }
    }
}

fn main() -> eframe::Result {
    // `ORB_UI_START_STATS` counts from here (task-179)
    let _ = orb_ui::app::PROCESS_START.set(std::time::Instant::now());
    #[cfg(all(windows, not(debug_assertions)))]
    attach_parent_console();
    // before anything that can panic: a panic writes a crash log and shows a box (task-157)
    orb_ui::crash::install(orb_ui::about::VERSION);
    let Args {
        demo,
        about,
        info,
        ai_song,
        ai_idea,
        ai_answer,
        play,
        rack,
        tracker,
        size,
        sized,
        ppp,
        shot,
        song,
        browse,
        debug_panic,
    } = parse_args(std::env::args().skip(1)).unwrap_or_else(|e| usage(e));
    if debug_panic == Some(DebugPanic::Start) {
        panic!("--debug-panic: a deliberate panic");
    }

    let panel = if demo { Panel::demo() } else { Panel::new() };
    // Keep the configuration read before audio starts; changes apply on the next launch.
    let settings = Settings::load();
    let audio_options = orb_player::output::OutputOptions {
        host: settings.audio_host.clone(),
        device: settings.audio_device.clone(),
        sample_rate: settings.audio_sample_rate,
    };
    // The window starts maximized; an explicit --size opens at that size instead.
    let main_window = orb_ui::app::MainWindow {
        // the menu bar is above the panel
        inner_size: egui::vec2(size[0], size[1] + MENU_H),
        // The minimum is half the native panel size (decision task-040).
        min_inner_size: egui::vec2(PANEL_W / 2.0, PANEL_H / 2.0 + MENU_H),
        maximized: !sized,
    };
    // While the startup worker runs, the window is a borderless splash in the middle of the
    // screen with the animated wordmark; it becomes the main window when the panel is ready.
    // A demo starts at once and a screenshot wants the final window from the first frame.
    let splash = !demo && shot.is_none();
    let viewport = egui::ViewportBuilder::default()
        .with_title("OpenRB-F38")
        .with_app_id("OpenRB-338")
        .with_icon(Arc::new(orb_ui::art::app_icon(256)));
    let viewport = if splash {
        viewport
            .with_inner_size(orb_ui::app::SPLASH_SIZE)
            .with_resizable(false)
            .with_decorations(false)
    } else {
        viewport
            .with_inner_size(main_window.inner_size)
            .with_min_inner_size(main_window.min_inner_size)
            .with_maximized(main_window.maximized)
    };
    let mut options = eframe::NativeOptions {
        viewport,
        centered: splash,
        ..Default::default()
    };
    options.wgpu_options.wgpu_setup = wgpu_setup();
    let result = eframe::run_native(
        "OpenRB-F38",
        options,
        Box::new(move |cc| {
            // always dark, whatever the system theme (task-127; `App::show` keeps it)
            cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
            // the texts are fixed, as on a desktop app: no text cursor, no selection; a label
            // meant to be copied opts in with `Label::selectable(true)` (the error box)
            cc.egui_ctx
                .all_styles_mut(|s| s.interaction.selectable_labels = false);
            // ORB_GPU_INFO=1 prints the adapter wgpu chose (scripts/appimage-smoke.sh)
            if std::env::var_os("ORB_GPU_INFO").is_some_and(|v| v == "1")
                && let Some(rs) = &cc.wgpu_render_state
            {
                let i = rs.adapter.get_info();
                eprintln!("gpu: {:?} {:?} {}", i.backend, i.device_type, i.name);
            }
            if let Some(ppp) = ppp {
                cc.egui_ctx.set_pixels_per_point(ppp);
            }
            match debug_panic {
                Some(DebugPanic::Window) => panic!("--debug-panic-window: a deliberate panic"),
                Some(DebugPanic::Thread) => {
                    std::thread::Builder::new()
                        .name("debug-panic".into())
                        .spawn(|| {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            panic!("--debug-panic-thread: a deliberate panic");
                        })
                        .expect("spawn the debug thread");
                }
                Some(DebugPanic::Start) | None => {}
            }
            let shot = shot.map(Shot::new);
            let mut app = App::with_settings(panel, shot, Settings::load());
            app.menu = true;
            app.enable_logo_anim();
            app.settings = settings;
            if let Some(idea) = ai_idea {
                app.ai.idea = idea;
            }
            app.ai.startup_answer = ai_answer;
            let startup_ui = orb_ui::app::StartupUi {
                browse,
                about,
                info,
                ai_song,
                play,
                rack,
                tracker,
            };
            if demo {
                app.action(|app| app.start(None));
                app.apply_startup_ui(startup_ui);
            } else {
                let (ready_tx, ready_rx) = mpsc::channel();
                let (stop_tx, stop_rx) = mpsc::channel();
                app.wait_for_startup(ready_rx, stop_tx, startup_ui);
                if splash {
                    app.splash_until_ready(main_window);
                }
                std::thread::Builder::new()
                    .name("orb-startup".into())
                    .spawn(move || {
                        let samples = rbm::standard::builtin_samples();
                        let (link, audio) =
                            Link::new(Arc::new(Tables::new()), Some(samples.clone()));
                        let mut start_errors = Vec::new();
                        let startup_song = song.and_then(|path| match session::open_song(&path) {
                            Ok(opened) => Some((path, opened)),
                            Err(error) => {
                                eprintln!("OpenRB-338: {error}");
                                start_errors.push(error);
                                None
                            }
                        });
                        let mut audio_start_errors = Vec::new();
                        let stream = match orb_player::output::start_with(audio, audio_options) {
                            Ok(stream) => {
                                eprintln!(
                                    "OpenRB-338: audio on {} ({} Hz{}, {} channels, {}, {})",
                                    stream.device,
                                    stream.config.sample_rate,
                                    if stream.resampled {
                                        ", resampled from 44100"
                                    } else {
                                        ""
                                    },
                                    stream.config.channels,
                                    stream.format,
                                    stream.buffer_text()
                                );
                                Some(stream)
                            }
                            Err(error) => {
                                eprintln!(
                                    "OpenRB-338: audio output: {error}; the panel runs without sound"
                                );
                                audio_start_errors.push(audio_error_text(&error));
                                None
                            }
                        };
                        let audio_health = stream.as_ref().map(orb_player::output::Stream::health);
                        let startup = orb_ui::app::Startup {
                            link,
                            samples,
                            audio_health,
                            startup_song,
                            start_errors,
                            audio_start_errors,
                        };
                        if ready_tx.send(startup).is_ok()
                            && let Some(stream) = stream
                        {
                            let _stream = stream;
                            let _ = stop_rx.recv();
                        }
                    })
                    .expect("start the initialization worker");
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        report_start_error(e);
        // the report is the one message; returning the error would print it a second time
        std::process::exit(1);
    }
    result
}

/// What the user is told when the audio output fails to open: the error, and on Linux a hint to
/// change the audio configuration (the backend/device/sample rate live in Options > Audio Output,
/// and the server may not be running).
fn audio_error_text(e: &dyn std::fmt::Display) -> String {
    let mut text = format!("Audio output: {e}; the panel runs without sound");
    if cfg!(target_os = "linux") {
        text.push_str(concat!(
            "\n\nLinux: no sound was opened. Check Options > Audio Output (host, device and ",
            "sample rate; a change applies after restart), and that ALSA, PipeWire or PulseAudio ",
            "is running on the system."
        ));
    }
    text
}

/// What the user is told when the window cannot be made: eframe's error, and for a wgpu
/// error (no adapter for the backends asked for) how to pick another backend.
fn start_error_text(e: &eframe::Error) -> String {
    let mut text = format!("OpenRB-F38 could not open its window: {e}");
    if matches!(
        e,
        eframe::Error::Wgpu(WgpuError::RequestAdapterError(_) | WgpuError::CreateSurfaceError(_))
    ) {
        text.push_str(concat!(
            "\n\nNo graphics adapter was found for the backends tried. The WGPU_BACKEND ",
            "environment variable picks the graphics backend: vulkan, gl or dx12 (Windows ",
            "uses dx12 by default)."
        ));
    }
    text
}

/// Prints `start_error_text` and shows it in a box (a release build on Windows has no console;
/// `ORB_UI_NO_CRASH_DIALOG` turns the box off).
fn report_start_error(e: &eframe::Error) {
    let text = start_error_text(e);
    eprintln!("{text}");
    if !orb_ui::crash::no_dialog() {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("OpenRB-F38")
            .set_description(text)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
}

/// The wgpu backends to ask for: `WGPU_BACKEND` when set, else DX12 only on Windows (Intel's
/// Vulkan driver, igvk64.dll, crashes at startup while wgpu enumerates it; issue #10) and
/// egui-wgpu's own `PRIMARY | GL` elsewhere.
fn wgpu_backends(from_env: Option<Backends>, windows: bool) -> Backends {
    from_env.unwrap_or(if windows {
        Backends::DX12
    } else {
        Backends::PRIMARY | Backends::GL
    })
}

/// egui-wgpu's default setup, with the backends of `wgpu_backends`.
fn wgpu_setup() -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends =
        wgpu_backends(Backends::from_env(), cfg!(target_os = "windows"));
    WgpuSetup::CreateNew(setup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_no_adapter_error_names_wgpu_backend() {
        let e = eframe::Error::Wgpu(WgpuError::CustomNativeAdapterSelectionError("x".into()));
        let t = start_error_text(&e);
        assert!(t.contains("could not open its window"), "{t}");
        assert!(!t.contains("WGPU_BACKEND"), "{t}");
        let e = eframe::Error::Wgpu(WgpuError::RequestAdapterError(
            eframe::wgpu::RequestAdapterError::NotFound {
                active_backends: Backends::DX12,
                requested_backends: Backends::DX12,
                supported_backends: Backends::DX12,
                no_fallback_backends: Backends::empty(),
                no_adapter_backends: Backends::DX12,
                incompatible_surface_backends: Backends::empty(),
            },
        ));
        assert!(start_error_text(&e).contains("WGPU_BACKEND"));
    }

    #[test]
    fn backends_default_is_dx12_on_windows_and_the_env_wins() {
        assert_eq!(wgpu_backends(None, true), Backends::DX12);
        assert_eq!(wgpu_backends(None, false), Backends::PRIMARY | Backends::GL);
        assert_eq!(
            wgpu_backends(Some(Backends::VULKAN), true),
            Backends::VULKAN
        );
        assert_eq!(wgpu_backends(Some(Backends::GL), false), Backends::GL);
    }

    fn parse(a: &[&str]) -> Result<Args, Exit> {
        parse_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_is_the_new_song() {
        let a = parse(&[]).unwrap();
        assert_eq!(a.song, None);
        assert!(!a.demo && !a.about && !a.info && !a.sized && !a.play);
        assert_eq!(a.size, [PANEL_W, PANEL_H]);
    }

    #[test]
    fn help_is_exit_0_and_a_bad_option_is_exit_2() {
        assert_eq!(parse(&["--help"]), Err(Exit::Help));
        assert_eq!(parse(&["-h"]), Err(Exit::Help));
        assert_eq!(parse(&["song.rbs", "--help"]), Err(Exit::Help));
        for bad in [
            &["--nope"][..],
            &["-x"],
            &["--size"],
            &["--size", "10"],
            &["--size", "axb"],
            &["--ppp", "x"],
            &["--screenshot"],
            &["--browse", "other"],
            &["a.rbs", "b.rbs"],
        ] {
            assert_eq!(parse(bad), Err(Exit::Bad), "{bad:?}");
        }
    }

    #[test]
    fn the_hidden_options_still_parse() {
        let a = parse(&[
            "--demo",
            "--size",
            "300x200",
            "--ppp",
            "2",
            "--browse",
            "export",
            "--about",
            "--info",
            "--screenshot",
            "out.png",
            "--play",
        ])
        .unwrap();
        assert!(a.demo && a.about && a.info && a.sized && a.play);
        assert_eq!(a.size, [300.0, 200.0]);
        assert_eq!(a.ppp, Some(2.0));
        assert_eq!(a.browse, Some(Mode::Export));
        assert_eq!(a.shot, Some("out.png".into()));
    }

    #[test]
    fn the_ai_song_options_are_for_screenshots() {
        let a = parse(&[
            "--ai-song",
            "--ai-idea",
            "dub techno",
            "--ai-answer",
            "a.orb.json",
        ])
        .unwrap();
        assert!(a.ai_song);
        assert_eq!(a.ai_idea.as_deref(), Some("dub techno"));
        assert_eq!(a.ai_answer, Some("a.orb.json".into()));
        assert_eq!(parse(&["--ai-idea"]), Err(Exit::Bad));
        assert!(!USAGE.contains("--ai-song"));
    }

    #[test]
    fn the_song_is_a_path_with_spaces_and_psn_is_ignored() {
        let a = parse(&["-psn_0_12345", "/my songs/a b.rbs"]).unwrap();
        assert_eq!(a.song, Some("/my songs/a b.rbs".into()));
        let a = parse(&["-psn_0_12345"]).unwrap();
        assert_eq!(a.song, None);
    }

    #[test]
    fn the_usage_shows_only_the_song() {
        assert!(USAGE.contains("[SONG]"));
        for hidden in [
            "--demo",
            "--size",
            "--ppp",
            "--browse",
            "--screenshot",
            "--about",
            "--info",
            "--play",
        ] {
            assert!(!USAGE.contains(hidden), "{hidden}");
        }
    }
}
