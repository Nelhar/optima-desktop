#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    if optima_desktop::win::run() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
