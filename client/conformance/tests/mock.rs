//! The conformance scenarios against the mock (`MockBackend`), on a
//! simulated clock: every run, everywhere. The same scenarios run against
//! a real server in the server's own tests
//! (`apps/kizuna/src/gateway/tests/socket/conformance.rs`).

use kizuna_client_conformance::{MockWorld, run_all};

#[test]
fn the_mock_answers_every_scenario_as_the_server_does() {
    run_all("mock", &mut MockWorld::open).assert_passed();
}
