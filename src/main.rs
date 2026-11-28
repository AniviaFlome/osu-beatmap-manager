mod exporter;
mod importer;
mod models;
mod realm_reader;

use anyhow::Result;
use clap::{Parser, Subcommand};
use console::style;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "obm",
    about = "Export and import osu!lazer beatmap collections via client.realm and CSV"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Parse local osu! databases and export collections to a CSV file.
    Export {
        /// Path to save the exported CSV file
        #[arg(default_value = "collections.csv")]
        output_csv: PathBuf,

        /// Path to your osu! folder (containing client.realm)
        #[arg(short = 'd', long = "osu-dir", default_value = "~/.local/share/osu/")]
        osu_dir: String,
    },

    /// Read an exported CSV file, download the missing beatmap sets (.osz) from a mirror, and natively import them into osu!lazer.
    Import {
        /// Path to the CSV file to import
        #[arg(default_value = "collections.csv")]
        input_csv: PathBuf,
    },
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if path == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(path)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Export {
            output_csv,
            osu_dir,
        } => {
            let expanded_dir = expand_tilde(&osu_dir);
            println!(
                "{}\nSource: {}\nDestination: {}\n",
                style("Exporting osu! collections").bold().cyan(),
                expanded_dir.display(),
                output_csv.display()
            );
            exporter::export_collections(&expanded_dir, &output_csv)?;
        }
        Commands::Import { input_csv } => {
            println!(
                "{}\nSource CSV: {}\n{}\n",
                style("Importing osu! beatmaps").bold().cyan(),
                input_csv.display(),
                style("Beatmaps will be downloaded temporarily and sent directly to osu!lazer.")
                    .italic()
            );
            importer::import_collections(&input_csv).await?;
        }
    }

    Ok(())
}
