use super::*;

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("shots-compare").chain(args.iter().copied()))
}

const COMPARE: [&str; 11] = [
    "compare", "--app", "mac", "--select", "mac.a.", "--taken", "t", "--commit", "c", "--volume",
    "v",
];

fn compare_with(base: &[&str]) -> Result<Cli, clap::Error> {
    let mut args: Vec<&str> = COMPARE.to_vec();
    args.extend(["--into", "o"]);
    args.extend(base);
    parse(&args)
}

/// A comparison compares with the base's rechecked findings and its report
/// together, or with an empty run, or with nothing; clap refuses any other
/// set, so `main` meets none.
#[test]
fn a_comparison_names_the_base_s_findings_with_its_report_or_an_empty_run_or_neither() {
    assert!(compare_with(&[]).is_ok());
    assert!(compare_with(&["--empty-before", "abc"]).is_ok());
    assert!(compare_with(&["--before-findings", "f", "--before-report", "r"]).is_ok());
    assert!(compare_with(&["--before-findings", "f"]).is_err());
    assert!(compare_with(&["--before-report", "r"]).is_err());
    assert!(
        compare_with(&[
            "--before-findings",
            "f",
            "--before-report",
            "r",
            "--empty-before",
            "abc"
        ])
        .is_err()
    );
}
