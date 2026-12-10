use std::time::{Duration, Instant};

use super::{Launch, Step, duration_label};

#[test]
fn each_step_says_what_it_is_doing() {
    assert_eq!(Step::Session.status(), "Restoring your session…");
    assert_eq!(Step::Connect.status(), "Connecting to the server…");
    assert_eq!(Step::Workspaces.status(), "Loading your workspaces…");
    assert_eq!(Step::Connect.name(), "Connect to the server");
}

#[test]
fn a_launch_knows_its_running_step_and_what_each_took() {
    let start = Instant::now();
    let mut launch = Launch::default();
    assert_eq!(launch.current(), None);

    launch.begin(Step::Session, start);
    launch.finish(Step::Session, start + Duration::from_millis(3));
    launch.begin(Step::Connect, start + Duration::from_millis(3));
    assert_eq!(launch.current(), Some(Step::Connect));

    let lines = launch.details(start + Duration::from_millis(6203));
    assert_eq!(
        lines,
        [
            "Restore your session: done in 3 ms",
            "Connect to the server: waiting, 6.2 s so far",
        ]
    );

    launch.finish(Step::Connect, start + Duration::from_secs(7));
    assert_eq!(launch.current(), None);
    assert!(launch.summary().contains("connect to the server 7.0 s"));
}

#[test]
fn it_turns_slow_only_while_a_step_runs_and_retry_waits_again() {
    let start = Instant::now();
    let mut launch = Launch::default();
    assert!(!launch.turn_slow(), "nothing running: never slow");

    launch.begin(Step::Connect, start);
    assert!(launch.turn_slow());
    assert!(launch.is_slow());
    assert!(!launch.turn_slow(), "already slow: nothing changes");

    launch.retry();
    assert!(!launch.is_slow());
    launch.begin(Step::Connect, start + Duration::from_secs(5));
    assert_eq!(
        launch.details(start + Duration::from_secs(6)),
        ["Connect to the server: waiting, 1.0 s so far"],
        "a step run again replaces its record"
    );
}

#[test]
fn durations_read_in_ms_then_seconds() {
    assert_eq!(duration_label(Duration::from_millis(42)), "42 ms");
    assert_eq!(duration_label(Duration::from_millis(1240)), "1.2 s");
}
