//! The comparing program, which an app repo's Bazel runs (compare_program.rs).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(if shots::compare_program::main(&args) {
        0
    } else {
        1
    });
}
