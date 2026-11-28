use crate::models::CollectionCsvRow;
use anyhow::Result;
use console::style;
use futures_util::StreamExt;
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub async fn import_collections(input_csv: &Path) -> Result<()> {
    if !input_csv.exists() {
        eprintln!(
            "{} Could not find CSV file at {}",
            style("Error:").bold().red(),
            input_csv.display()
        );
        return Ok(());
    }

    let records: Vec<CollectionCsvRow> = match read_csv_rows(input_csv) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{} {e}", style("Error reading CSV file:").bold().red());
            return Ok(());
        }
    };

    let unique_sets = deduplicate_sets(records);

    println!(
        "{}",
        style(format!(
            "Found {} unique beatmap sets to download.",
            unique_sets.len()
        ))
        .bold()
        .green()
    );

    let output_dir = std::env::temp_dir()
        .join("osu-beatmap-manager-downloads")
        .join(Uuid::new_v4().to_string());
    std::fs::create_dir_all(&output_dir)?;
    let _temp_guard = TempDirGuard(output_dir.clone());

    let http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("osu-beatmap-manager/1.0 (https://github.com/aniviaflome/osu-beatmap-manager)")
        .build()?;

    let mut success_count: usize = 0;

    for row in &unique_sets {
        let set_id = row.beatmap_set_id;
        let url = &row.download_link;
        let artist = sanitize_filename(&row.artist);
        let title = sanitize_filename(&row.title);
        let filename = format!("{set_id} {artist} - {title}.osz");
        let dest_path = output_dir.join(&filename);

        if dest_path.exists() {
            println!(
                "{} {filename} already exists.",
                style("Skipping:").bold().yellow()
            );
            success_count += 1;
            continue;
        }

        let pb = ProgressBar::new(0);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("{msg:>20} [{bar:30.cyan/blue}] {percent:>3}% {bytes}/{total_bytes} ({bytes_per_sec}, ETA {eta})")
                .unwrap()
                .progress_chars("#>-"),
        );
        pb.set_message(format!("Downloading {set_id}..."));

        match download_file(&http_client, url, &dest_path, &pb).await {
            Ok(()) => {
                pb.finish();
                success_count += 1;
            }
            Err(e) => {
                pb.abandon();
                eprintln!(
                    "{} {e}",
                    style(format!("Failed to download {url}:")).bold().red()
                );
                let _ = std::fs::remove_file(&dest_path);
            }
        }
    }

    println!(
        "{} Successfully downloaded {}/{} beatmap sets.",
        style("Finished!").bold().green(),
        success_count,
        unique_sets.len()
    );

    let osz_files: Vec<PathBuf> = std::fs::read_dir(&output_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("osz"))
        .collect();

    if osz_files.is_empty() {
        return Ok(());
    }

    if let Some(osu_bin) = get_osu_executable() {
        println!(
            "{}",
            style(format!(
                "Auto-importing {} beatmaps into osu!lazer...",
                osz_files.len()
            ))
            .bold()
            .cyan()
        );

        let mut import_count: usize = 0;
        for osz in &osz_files {
            match Command::new(&osu_bin).arg(osz).spawn() {
                Ok(_) => import_count += 1,
                Err(e) => {
                    let name = osz
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    eprintln!(
                        "{} {e}",
                        style(format!("Failed to run osu! auto-import for {name}:"))
                            .bold()
                            .red()
                    );
                }
            }
        }

        if import_count > 0 {
            println!(
                "\n{} They are now processing in the background.",
                style(format!(
                    "Successfully ran import command for {import_count} beatmap(s)!"
                ))
                .bold()
                .green()
            );
        }

        let pb = ProgressBar::new(10);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("{msg} [{bar:30.yellow/blue}] ETA {eta}")
                .unwrap()
                .progress_chars("#>-"),
        );
        pb.set_message(
            style("Waiting for osu! to finish copying files before cleanup...")
                .bold()
                .yellow()
                .to_string(),
        );
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            pb.inc(1);
        }
        pb.finish_and_clear();

        drop(_temp_guard);
        println!(
            "{}",
            style("Temporary files cleaned up successfully!")
                .bold()
                .green()
        );
    } else {
        println!(
            "{} Could not find osu! executable in PATH. Automatic import was aborted.",
            style("Next Step:").bold().yellow()
        );
    }

    Ok(())
}

fn read_csv_rows(input_csv: &Path) -> Result<Vec<CollectionCsvRow>> {
    let mut reader = csv::Reader::from_path(input_csv)?;
    let mut rows = Vec::new();
    for rec in reader.deserialize() {
        rows.push(rec?);
    }
    Ok(rows)
}

async fn download_file(
    client: &reqwest::Client,
    url: &str,
    dest_path: &Path,
    pb: &ProgressBar,
) -> Result<()> {
    let response = client.get(url).send().await?.error_for_status()?;
    if let Some(total) = response.content_length() {
        pb.set_length(total);
    }

    let mut file = tokio::fs::File::create(dest_path).await?;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes).await?;
        pb.inc(bytes.len() as u64);
    }
    file.flush().await?;
    Ok(())
}

pub fn deduplicate_sets(records: Vec<CollectionCsvRow>) -> Vec<CollectionCsvRow> {
    let mut seen = HashSet::new();
    records
        .into_iter()
        .filter(|r| r.beatmap_set_id > 0 && seen.insert(r.beatmap_set_id))
        .collect()
}

pub fn sanitize_filename(input: &str) -> String {
    let value = if input.is_empty() { "Unknown" } else { input };
    value
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            _ => c,
        })
        .collect()
}

fn get_osu_executable() -> Option<PathBuf> {
    for candidate in ["osu!", "osu-lazer", "osu-lazer-bin"] {
        if let Ok(path) = which::which(candidate) {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_row(set_id: i32) -> CollectionCsvRow {
        CollectionCsvRow {
            collection: "Favs".to_string(),
            artist: "Artist".to_string(),
            title: "Title".to_string(),
            difficulty: "Insane".to_string(),
            star_rating: 5.12,
            bpm: 180.0,
            cs: 4.0,
            ar: 9.0,
            od: 8.0,
            hp: 6.0,
            length: "02:30".to_string(),
            ruleset: "osu".to_string(),
            status: "ranked".to_string(),
            beatmap_id: 100,
            beatmap_set_id: set_id,
            md5: "abc123".to_string(),
            download_link: format!("https://catboy.best/d/{set_id}"),
            preview_link: format!("https://b.ppy.sh/preview/{set_id}.mp3"),
        }
    }

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename(""), "Unknown");
        assert_eq!(sanitize_filename("A/B\\C\0D"), "A_B_C_D");
        assert_eq!(sanitize_filename("Normal Title"), "Normal Title");
    }

    #[test]
    fn test_deduplicate_sets() {
        let rows = vec![sample_row(0), sample_row(-1), sample_row(42), sample_row(7), sample_row(42)];
        let deduped = deduplicate_sets(rows);
        let ids: Vec<i32> = deduped.into_iter().map(|r| r.beatmap_set_id).collect();
        assert_eq!(ids, vec![42, 7]);
    }

    #[test]
    fn test_csv_roundtrip_headers() {
        let row = sample_row(12345);
        let mut wtr = csv::Writer::from_writer(vec![]);
        wtr.serialize(&row).unwrap();
        let data = String::from_utf8(wtr.into_inner().unwrap()).unwrap();
        let header = data.lines().next().unwrap();
        assert_eq!(
            header,
            "Collection,Artist,Title,Difficulty,StarRating,BPM,CS,AR,OD,HP,Length,Ruleset,Status,BeatmapID,BeatmapSetID,MD5,DownloadLink,PreviewLink"
        );
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let parsed: CollectionCsvRow = rdr.deserialize().next().unwrap().unwrap();
        assert_eq!(parsed, row);
    }
}
