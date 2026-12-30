//! Console companion, never a command-line switch on the GUI application.
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (editing, glass) = match (args.next().as_deref().and_then(|v| v.to_str()), args.next()) {
        (Some("--frame-wide" | "--gdi-wide"), None) => (false, false),
        (Some("--frame-min" | "--gdi-min"), None) => (true, false),
        (Some("--glass-wide"), None) => (false, true),
        (Some("--glass-min"), None) => (true, true),
        (Some("--compose"), None) => return optima_desktop::win::probe(),
        (Some("--steps"), None) => return optima_desktop::win::serve(false),
        (Some("--glass-steps"), None) => return optima_desktop::win::serve(true),
        _ => {
            return Err(io::Error::other(
                "expected --{frame,gdi,glass}-{wide,min}, --steps or --glass-steps",
            ));
        }
    };
    let pixels = optima_desktop::win::render_frame(editing, glass);
    io::stdout().lock().write_all(&pixels)
}
