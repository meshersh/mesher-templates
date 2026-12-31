//! The intake as the command a host runs: `my-intake manifest` prints what it
//! is, `my-intake handle` reads one request on stdin and prints its events.

use my_intake::{handle, manifest};

fn main() {
    std::process::exit(mesher_intake_sdk::run(&manifest(), handle));
}
