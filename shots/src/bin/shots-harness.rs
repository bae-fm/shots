//! `shots-harness <platform> --into <folder>`: writes the harness of the
//! platform (mac, ios or android) into the folder, as `shots-checker harness`
//! does (harness.rs).

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "shots-harness")]
struct Cli {
    /// The platform whose harness to write: mac, ios or android.
    platform: String,
    /// The folder to write, such as <app>/shots-harness. The program writes
    /// the folder whole, with a .gitignore that keeps it out of the app's
    /// commits, and leaves a folder that already holds this harness
    /// untouched. It refuses a folder that holds other files.
    #[arg(long)]
    into: PathBuf,
}

fn main() {
    let cli = Cli::parse();
    if let Err(message) = shots::write_harness(&cli.platform, &cli.into) {
        eprintln!("shots-harness: {message}");
        std::process::exit(1);
    }
}
