//! Console companion, never a command-line switch on the GUI application.
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let editing = match (args.next().as_deref().and_then(|v| v.to_str()), args.next()) {
        (Some("--frame-wide"), None) => false,
        (Some("--frame-min"), None) => true,
        (Some("--steps"), None) => return optima_desktop::win::serve(),
        _ => {
            return Err(io::Error::other(
                "expected --frame-wide, --frame-min or --steps",
            ));
        }
    };
    let pixels = optima_desktop::win::reference_frame(editing);
    io::stdout().lock().write_all(&pixels)
}
