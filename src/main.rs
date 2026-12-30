//! opendisplay-win-gui — a liquid-glass front end for the opendisplay-win
//! sender.
//!
//! This binary never speaks the OpenDisplay protocol. It reads the sender's
//! log, edits its config, runs its one-off commands and (in managed mode)
//! starts its headless senders.

#![windows_subsystem = "windows"]

mod app;
mod core;
mod theme;
mod tray;
mod ui;

use std::path::PathBuf;

use app::App;
use core::supervisor::RunMode;

const USAGE: &str = "\
opendisplay-win-gui — opendisplay-win 发送端的图形外壳

用法：
  opendisplay-win-gui [选项]

选项：
  --exe <路径>          发送端 opendisplay-win.exe 的位置
  --mode <companion|managed>
                        伴随模式（默认，官方托盘照常运行）或托管模式
  --log <路径>          调试用：改读这个日志文件
  --no-vibrancy         关闭窗口毛玻璃（改用不透明底色）
  -h, --help            显示这段说明
";

struct Cli {
    exe: Option<PathBuf>,
    mode: Option<RunMode>,
    log: Option<PathBuf>,
    vibrancy: Option<bool>,
}

/// Attach to the invoking terminal's console only when printing CLI help/errors,
/// so double-clicking the app never spawns a black console window.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

fn parse_cli() -> Result<Cli, String> {
    let mut cli = Cli {
        exe: None,
        mode: None,
        log: None,
        vibrancy: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                attach_parent_console();
                print!("{USAGE}");
                std::process::exit(0);
            }
            "--exe" => {
                let value = args.next().ok_or("--exe 需要一个路径")?;
                cli.exe = Some(PathBuf::from(value));
            }
            "--mode" => {
                let value = args.next().ok_or("--mode 需要 companion 或 managed")?;
                cli.mode = Some(RunMode::parse(&value));
            }
            "--log" => {
                let value = args.next().ok_or("--log 需要一个路径")?;
                cli.log = Some(PathBuf::from(value));
            }
            "--no-vibrancy" => cli.vibrancy = Some(false),
            other => return Err(format!("不认识的参数：{other}")),
        }
    }
    Ok(cli)
}

fn main() {
    let cli = match parse_cli() {
        Ok(cli) => cli,
        Err(message) => {
            attach_parent_console();
            eprintln!("{message}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let settings = app::GuiSettings::load();
    let vibrancy = cli.vibrancy.unwrap_or(settings.vibrancy);
    let window = settings.window;

    let viewport = egui::ViewportBuilder::default()
        .with_title("opendisplay-win")
        .with_app_id("opendisplay-win-gui")
        .with_icon(egui::IconData {
            rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
            width: 64,
            height: 64,
        })
        .with_inner_size(egui::vec2(window.width, window.height))
        .with_min_inner_size(egui::vec2(480.0, 360.0))
        .with_maximized(window.maximized)
        // No system title bar: the app draws its own, so it can be glass too.
        // Resizing is handled by the edge handles in `ui::chrome`.
        .with_decorations(false)
        .with_resizable(true)
        .with_taskbar(true)
        .with_transparent(vibrancy);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let result = eframe::run_native(
        "opendisplay-win-gui",
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            app.apply_cli(cli.exe.clone(), cli.mode, cli.log.clone(), cli.vibrancy);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );

    if let Err(e) = result {
        attach_parent_console();
        eprintln!("界面启动失败：{e}");
        std::process::exit(1);
    }
}
