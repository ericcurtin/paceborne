// SPDX-License-Identifier: Apache-2.0
//! Where foods come from: a small table that is always there, a barcode reader for camera pictures,
//! an open food service that is asked only when it is switched on, and a line of text.

pub mod barcode;
pub mod ideas;
pub mod lookup;
pub mod say;
pub mod table;
pub mod text;
mod tongue;

/// Shown wherever a food of the table or of the service is shown.
pub fn credit(source: &str) -> &'static str {
    match source {
        table::SOURCE => table::CREDIT,
        lookup::SOURCE => lookup::CREDIT,
        ideas::SOURCE => ideas::CREDIT,
        "own" => "Entered by you",
        "recipe" => "From your recipe",
        _ => "",
    }
}
