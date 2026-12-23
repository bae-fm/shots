//! The drawing program, which an app repo's Bazel runs (draw_program.rs).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(if drawing::draw_program::main(&args) {
        0
    } else {
        1
    });
}
