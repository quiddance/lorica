//! Count cosmetic candidates in a local list without disclosing any selectors.
use lorica::{Category, Snapshot, Source};
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let source = Source {
        id: "sample",
        category: Category::Ads,
        minimum: 1,
    };
    let snapshot = Snapshot::bundled([(source, text.as_str())])?;
    println!("{:?}", snapshot.cosmetic_counts());
    Ok(())
}
