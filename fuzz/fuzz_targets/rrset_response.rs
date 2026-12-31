//! Decoding any body as an RRset gives values or an error, and never panics.

#![no_main]

#[allow(dead_code)] // The target calls one of the functions of the file.
#[path = "../../src/desec/wire.rs"]
mod wire;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|body: &[u8]| {
    let _ = wire::records(body);
});
