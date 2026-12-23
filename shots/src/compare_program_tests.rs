use super::*;

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("shots-compare").chain(args.iter().copied()))
}

const COMPARE: [&str; 9] = [
    "compare", "--app", "mac", "--select", "mac.a.", "--taken", "t", "--commit", "c",
];

fn compare_with(base: &[&str]) -> Result<Cli, clap::Error> {
    let mut args: Vec<&str> = COMPARE.to_vec();
    args.extend(["--into", "o"]);
    args.extend(base);
    parse(&args)
}

/// A comparison compares with the base's rechecked findings and its report
/// together, or with nothing; clap refuses one without the other, so `main`
/// meets neither.
#[test]
fn a_comparison_names_the_base_s_findings_with_its_report_or_neither() {
    assert!(compare_with(&[]).is_ok());
    assert!(compare_with(&["--before-findings", "f", "--before-report", "r"]).is_ok());
    assert!(compare_with(&["--before-findings", "f"]).is_err());
    assert!(compare_with(&["--before-report", "r"]).is_err());
}

#[test]
fn a_comparison_names_each_added_scene() {
    let cli = compare_with(&["--added", "mac.a.b", "--added", "mac.a.c"]).unwrap();
    let Step::Compare { added, .. } = cli.step else {
        panic!("the arguments name the compare step");
    };
    assert_eq!(added, ["mac.a.b", "mac.a.c"]);
}
