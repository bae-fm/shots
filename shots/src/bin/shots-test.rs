//! The program of the shots test, which an app repo's Bazel runs
//! (shots_test.rs).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(if shots::shots_test::main(&args) { 0 } else { 1 });
}
