//! Local Discord JSON to DC Lang converter.
use std::io::{self, Write};
fn run() -> dcl::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().unwrap_or_else(|| "-".into());
    let output = args.next().unwrap_or_else(|| "-".into());
    let usage = "Usage: dc-import [input.json|-] [output.dc|-]";
    if input == "--help" {
        println!("{usage}");
        return Ok(());
    }
    if args.next().is_some() {
        return Err(dcl::Error(usage.into()));
    }
    let source = if input == "-" {
        dcl::import_reader(io::stdin().lock())?
    } else {
        dcl::import_file(input)?
    };
    if output == "-" {
        io::stdout().lock().write_all(source.as_bytes())?
    } else {
        std::fs::write(output, source)?
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("dc-import: {e}");
        std::process::exit(1)
    }
}
