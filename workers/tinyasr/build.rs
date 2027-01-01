//! Tests that need a speech model are ignored unless a folder with one is named.

use std::io::{self, Write};

fn main() -> io::Result<()> {
    writeln!(
        io::stdout(),
        "cargo::rerun-if-env-changed=LOOSETYPE_TINYASR_MODELS\n\
         cargo::rustc-check-cfg=cfg(speech_model)"
    )?;
    if std::env::var_os("LOOSETYPE_TINYASR_MODELS").is_some() {
        writeln!(io::stdout(), "cargo::rustc-cfg=speech_model")?;
    }
    Ok(())
}
