#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::Size;

use nava::config::AppPaths;
use nava::ui::App;

fn main() {
    install_panic_reporter();
    if let Err(error) = run() {
        log::error!("fatal: {error}");
        // Release builds have no console; make sure the user learns why nothing happened.
        rfd::MessageDialog::new()
            .set_title("Nava could not start")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

/// Make panics impossible to miss.
///
/// Release builds have no console (`windows_subsystem = "windows"`) and a panic never
/// reaches the `Err` branch of `run()`. Without this hook, a crash anywhere in the
/// windowing or rendering stack (before the window is shown) looks exactly like
/// "the icon was clicked and nothing happened": no window, no message, and the
/// process dies before the task manager can even list it. The hook appends the panic
/// to the log file and raises a dialog before the process goes down.
fn install_panic_reporter() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let report = format!(
            "Nava {} panicked on thread '{}':\n{info}",
            env!("CARGO_PKG_VERSION"),
            thread.name().unwrap_or("<unnamed>"),
        );
        // env_logger may not be initialised yet (a panic during startup) and stderr is
        // invisible in release builds, so write straight to the log file.
        let log_path = AppPaths::resolve().log();
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            use std::io::Write;
            let _ = writeln!(
                file,
                "[{} PANIC] {report}\nbacktrace:\n{}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                std::backtrace::Backtrace::force_capture(),
            );
        }
        // Keep the default behaviour: a readable message on the console/debugger.
        default_hook(info);
        rfd::MessageDialog::new()
            .set_title("Nava crashed")
            .set_description(format!(
                "{report}\n\nA detailed report was written to:\n{}",
                log_path.display()
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }));
}

/// Thread-safe append-only log file writer.
struct LogWriter(std::sync::Mutex<std::fs::File>);

impl std::io::Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

/// The application icon shown in the task bar and window switcher.
fn window_icon() -> Option<iced::window::Icon> {
    let image = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    iced::window::icon::from_rgba(image.into_raw(), width, height).ok()
}

fn run() -> iced::Result {
    let paths = AppPaths::resolve();
    let _ = paths.ensure();

    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.log())
        .map(|file| Box::new(LogWriter(std::sync::Mutex::new(file))) as Box<dyn std::io::Write + Send>)
        .unwrap_or_else(|_| Box::new(std::io::sink()));

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,nava=info"))
        .target(env_logger::Target::Pipe(log_file))
        .format(|buf, record| {
            use std::io::Write;
            writeln!(buf, "[{} {}] {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), record.level(), record.args())
        })
        .init();

    log::info!("Nava {} starting, data dir: {}", env!("CARGO_PKG_VERSION"), paths.display());

    iced::application(nava::ui::boot, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: Size::new(1180.0, 760.0),
            min_size: Some(Size::new(880.0, 600.0)),
            exit_on_close_request: false,
            icon: window_icon(),
            ..Default::default()
        })
        .font(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Medium.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice())
        .default_font(nava::ui::theme::FONT_REGULAR)
        .run()
}
