use monitor_cli::args::ArgsError;
use monitor_cli::repeat::{split_repeat, Repeat};
use std::time::Duration;

fn split(text: &str) -> Result<(Vec<String>, Option<Repeat>), ArgsError> {
    let args: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    split_repeat(&args)
}

#[test]
fn the_pace_is_taken_out_and_the_other_arguments_stay() {
    let (rest, repeat) = split("--catalog c --every 60 --pin a=b --times 3").unwrap();
    assert_eq!(rest, ["--catalog", "c", "--pin", "a=b"]);
    let every = Duration::from_secs(60);
    assert_eq!(
        repeat,
        Some(Repeat {
            every,
            times: Some(3)
        })
    );
    assert_eq!(split("--every 5").unwrap().1.unwrap().times, None);
    assert_eq!(split("--catalog c").unwrap().1, None);
}

#[test]
fn a_pace_that_makes_no_sense_is_refused() {
    for text in [
        "--every",
        "--every x",
        "--every -5",
        "--every 4",
        "--every 86401",
        "--times 2",
        "--every 60 --times 0",
    ] {
        assert!(split(text).is_err(), "{text}");
    }
}
