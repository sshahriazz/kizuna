//! Any bytes: decoding never panics, and whatever decodes re-encodes to a
//! frame that decodes to the same value.
#![no_main]

use kizuna_contract_envelope::{decode, encode};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(frame) = decode(data) {
        let again = decode(&encode(&frame)).expect("a decoded frame re-decodes");
        assert_eq!(again, frame);
    }
});
