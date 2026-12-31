use anyhow::Result;
use clap::Parser;

/// Greets someone.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Who to greet
    #[arg(default_value = "world")]
    name: String,
}

fn main() -> Result<()> {
    let args = Args::parse();
    println!("Hello, {}!", args.name);
    Ok(())
}
