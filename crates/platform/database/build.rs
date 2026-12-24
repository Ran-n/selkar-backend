/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:55.173576
+ Revised: 	2026/12/24 12:21:55.173576
*/

//! Rebuilds this crate when a migration changes, because they are compiled into it.

fn main() {
    println!("cargo:rerun-if-changed=../../../migrations");
}
