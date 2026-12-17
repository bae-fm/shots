//! `shots-checker <command>`: the shots checker's commands, which `builds shots
//! <command>` runs (program.rs).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(if shots::program::main(&args) { 0 } else { 1 });
}
