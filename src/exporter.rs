use crate::models::CollectionCsvRow;
use crate::realm_reader::RealmDb;
use anyhow::Result;
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

pub fn export_collections(osu_dir: &Path, output_csv: &Path) -> Result<()> {
    let realm_path = osu_dir.join("client.realm");
    if !realm_path.exists() {
        eprintln!(
            "{} Could not find client.realm at {}",
            style("Error:").bold().red(),
            realm_path.display()
        );
        return Ok(());
    }

    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.cyan} {msg}")
            .unwrap(),
    );
    spinner.set_message("Opening client.realm and extracting metadata...");
    spinner.enable_steady_tick(Duration::from_millis(80));

    let export_result = extract_and_write(&realm_path, output_csv);
    spinner.finish_and_clear();

    match export_result {
        Ok(stats) => {
            println!(
                "{}",
                style(format!(
                    "Parsed {} collections and {} total online map difficulties.",
                    stats.parsed_collections_count, stats.found_maps_count
                ))
                .bold()
                .green()
            );

            if stats.missing_beatmaps_count > 0 {
                println!(
                    "{} {} beatmaps were in collections but not found in the realm dataset (they might lack Online IDs). They were skipped.",
                    style("Warning:").bold().yellow(),
                    stats.missing_beatmaps_count
                );
            }

            println!(
                "{}",
                style(format!(
                    "Successfully exported {} Beatmap mappings to {}",
                    stats.successful_exports_count,
                    output_csv.display()
                ))
                .bold()
                .green()
            );
            Ok(())
        }
        Err(e) => {
            eprintln!("{} {e}", style("Error:").bold().red());
            Ok(())
        }
    }
}

struct ExportStats {
    parsed_collections_count: usize,
    found_maps_count: usize,
    missing_beatmaps_count: usize,
    successful_exports_count: usize,
}

fn extract_and_write(realm_path: &Path, output_csv: &Path) -> Result<ExportStats> {
    let db = RealmDb::open_readonly(realm_path)?;

    // Resolve classes
    let col_class = db.require_class("BeatmapCollection")?;
    let bm_class = db.require_class("Beatmap")?;
    let set_class = db.require_class("BeatmapSet")?;
    let meta_class = db.require_class("BeatmapMetadata")?;
    let diff_class = db.require_class("BeatmapDifficulty")?;
    let ruleset_class = db.require_class("Ruleset")?;

    // Resolve BeatmapCollection properties
    let col_name_prop = db.require_property(col_class, "Name")?;
    let col_hashes_prop = db.require_property(col_class, "BeatmapMD5Hashes")?;

    // Resolve Beatmap properties
    let bm_set_prop = db.require_property(bm_class, "BeatmapSet")?;
    let bm_meta_prop = db.require_property(bm_class, "Metadata")?;
    let bm_diff_prop = db.require_property(bm_class, "Difficulty")?;
    let bm_ruleset_prop = db.require_property(bm_class, "Ruleset")?;
    let bm_diff_name_prop = db.require_property(bm_class, "DifficultyName")?;
    let bm_star_prop = db.require_property(bm_class, "StarRating")?;
    let bm_bpm_prop = db.require_property(bm_class, "BPM")?;
    let bm_length_prop = db.require_property(bm_class, "Length")?;
    let bm_status_prop = db.require_property(bm_class, "Status")?;
    let bm_online_id_prop = db.require_property(bm_class, "OnlineID")?;
    let bm_md5_prop = db.require_property(bm_class, "MD5Hash")?;
    let bm_hash_prop = db.require_property(bm_class, "Hash")?;

    // Resolve linked class properties
    let set_online_id_prop = db.require_property(set_class, "OnlineID")?;
    let meta_artist_prop = db.require_property(meta_class, "Artist")?;
    let meta_title_prop = db.require_property(meta_class, "Title")?;
    let diff_cs_prop = db.require_property(diff_class, "CircleSize")?;
    let diff_ar_prop = db.require_property(diff_class, "ApproachRate")?;
    let diff_od_prop = db.require_property(diff_class, "OverallDifficulty")?;
    let diff_hp_prop = db.require_property(diff_class, "DrainRate")?;
    let ruleset_short_name_prop = db.require_property(ruleset_class, "ShortName")?;
    let ruleset_online_id_prop = db.require_property(ruleset_class, "OnlineID")?;

    // Read all BeatmapCollection objects
    let collections = db.all_objects(col_class)?;
    let parsed_collections_count = collections.count()?;
    let mut md5_to_cols: HashMap<String, Vec<String>> = HashMap::new();

    for i in 0..parsed_collections_count {
        let col = collections.get_object(i)?;
        let Some(name) = col.get_string(col_name_prop)? else {
            continue;
        };

        for hash in col.get_string_list(col_hashes_prop)? {
            md5_to_cols.entry(hash).or_default().push(name.clone());
        }
    }

    // Read all Beatmap objects
    let beatmaps = db.all_objects(bm_class)?;
    let beatmap_count = beatmaps.count()?;

    let mut rows: Vec<CollectionCsvRow> = Vec::new();
    let mut exported_md5s: HashSet<String> = HashSet::new();
    let mut found_maps_count: usize = 0;

    for i in 0..beatmap_count {
        let bm = beatmaps.get_object(i)?;

        let md5_primary = bm.get_string(bm_md5_prop)?.unwrap_or_default();
        let md5 = if !md5_primary.is_empty() {
            md5_primary
        } else {
            bm.get_string(bm_hash_prop)?.unwrap_or_default()
        };
        if md5.is_empty() {
            continue;
        }

        let set_obj = bm.get_linked_object(bm_set_prop)?;
        let online_set_id = match set_obj {
            Some(ref s) => s.get_i64(set_online_id_prop)?.unwrap_or(0) as i32,
            None => 0,
        };
        if online_set_id <= 0 {
            continue;
        }

        found_maps_count += 1;

        let cols: Vec<String> = match md5_to_cols.get(&md5) {
            Some(col_list) if !col_list.is_empty() => {
                exported_md5s.insert(md5.clone());
                col_list.clone()
            }
            Some(_) => {
                exported_md5s.insert(md5.clone());
                vec!["None".to_string()]
            }
            None => vec!["None".to_string()],
        };

        let meta_obj = bm.get_linked_object(bm_meta_prop)?;
        let (artist, title) = match meta_obj {
            Some(ref m) => (
                m.get_string(meta_artist_prop)?
                    .unwrap_or_else(|| "Unknown".to_string()),
                m.get_string(meta_title_prop)?
                    .unwrap_or_else(|| "Unknown".to_string()),
            ),
            None => ("Unknown".to_string(), "Unknown".to_string()),
        };

        let diff_name_raw = bm.get_string(bm_diff_name_prop)?.unwrap_or_default();
        let diff_name = if diff_name_raw.is_empty() {
            "Unknown".to_string()
        } else {
            diff_name_raw
        };

        let star_rating = round2(bm.get_f64(bm_star_prop)?.unwrap_or(0.0));
        let bpm = round2(bm.get_f64(bm_bpm_prop)?.unwrap_or(0.0));

        let diff_obj = bm.get_linked_object(bm_diff_prop)?;
        let (cs, ar, od, hp) = match diff_obj {
            Some(ref d) => (
                round2(d.get_f32(diff_cs_prop)?.unwrap_or(0.0) as f64),
                round2(d.get_f32(diff_ar_prop)?.unwrap_or(0.0) as f64),
                round2(d.get_f32(diff_od_prop)?.unwrap_or(0.0) as f64),
                round2(d.get_f32(diff_hp_prop)?.unwrap_or(0.0) as f64),
            ),
            None => (0.0, 0.0, 0.0, 0.0),
        };

        let length_ms = bm.get_f64(bm_length_prop)?.unwrap_or(0.0);
        let length = format_length_mm_ss(length_ms);

        let ruleset_obj = bm.get_linked_object(bm_ruleset_prop)?;
        let ruleset = match ruleset_obj {
            Some(ref r) => {
                let ruleset_id = r.get_i64(ruleset_online_id_prop)?.unwrap_or(0) as i32;
                match r.get_string(ruleset_short_name_prop)? {
                    Some(short) => short,
                    None => map_ruleset_id(ruleset_id),
                }
            }
            None => map_ruleset_id(0),
        };

        let status_code = bm.get_i64(bm_status_prop)?.unwrap_or(0) as i32;
        let status = map_status(status_code);
        let beatmap_id = bm.get_i64(bm_online_id_prop)?.unwrap_or(0) as i32;
        let download_link = format!("https://catboy.best/d/{online_set_id}");
        let preview_link = format!("https://b.ppy.sh/preview/{online_set_id}.mp3");

        for c in cols {
            rows.push(CollectionCsvRow {
                collection: c,
                artist: artist.clone(),
                title: title.clone(),
                difficulty: diff_name.clone(),
                star_rating,
                bpm,
                cs,
                ar,
                od,
                hp,
                length: length.clone(),
                ruleset: ruleset.clone(),
                status: status.clone(),
                beatmap_id,
                beatmap_set_id: online_set_id,
                md5: md5.clone(),
                download_link: download_link.clone(),
                preview_link: preview_link.clone(),
            });
        }
    }

    let successful_exports_count = rows.len();
    let mut writer = csv::Writer::from_path(output_csv)?;
    for row in &rows {
        writer.serialize(row)?;
    }
    writer.flush()?;

    let missing_beatmaps_count = md5_to_cols.len().saturating_sub(exported_md5s.len());

    Ok(ExportStats {
        parsed_collections_count,
        found_maps_count,
        missing_beatmaps_count,
        successful_exports_count,
    })
}

pub fn round2(val: f64) -> f64 {
    // Banker's rounding (round half to even) to match C# Math.Round(double, 2)
    let scaled = val * 100.0;
    let rounded = scaled.round_ties_even() / 100.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

pub fn format_length_mm_ss(length_ms: f64) -> String {
    let total_seconds = (length_ms.max(0.0) / 1000.0).floor() as u64;
    let minutes = (total_seconds / 60) % 60;
    let seconds = total_seconds % 60;
    format!("{minutes:02}:{seconds:02}")
}

pub fn map_ruleset_id(ruleset_id: i32) -> String {
    match ruleset_id {
        0 => "osu!".to_string(),
        1 => "taiko".to_string(),
        2 => "catch".to_string(),
        3 => "mania".to_string(),
        other => format!("unknown({other})"),
    }
}

pub fn map_status(status: i32) -> String {
    match status {
        -2 => "graveyard".to_string(),
        -1 => "WIP".to_string(),
        0 => "pending".to_string(),
        1 => "ranked".to_string(),
        2 => "approved".to_string(),
        3 => "qualified".to_string(),
        4 => "loved".to_string(),
        other => format!("unknown({other})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_length_mm_ss() {
        assert_eq!(format_length_mm_ss(0.0), "00:00");
        assert_eq!(format_length_mm_ss(95_400.0), "01:35");
        assert_eq!(format_length_mm_ss(180_000.0), "03:00");
        assert_eq!(format_length_mm_ss(3_665_000.0), "01:05");
    }

    #[test]
    fn test_map_status() {
        assert_eq!(map_status(-2), "graveyard");
        assert_eq!(map_status(-1), "WIP");
        assert_eq!(map_status(0), "pending");
        assert_eq!(map_status(1), "ranked");
        assert_eq!(map_status(2), "approved");
        assert_eq!(map_status(3), "qualified");
        assert_eq!(map_status(4), "loved");
        assert_eq!(map_status(99), "unknown(99)");
    }

    #[test]
    fn test_map_ruleset_id() {
        assert_eq!(map_ruleset_id(0), "osu!");
        assert_eq!(map_ruleset_id(1), "taiko");
        assert_eq!(map_ruleset_id(2), "catch");
        assert_eq!(map_ruleset_id(3), "mania");
        assert_eq!(map_ruleset_id(7), "unknown(7)");
    }

    #[test]
    fn test_round2() {
        assert_eq!(round2(4.567), 4.57);
        assert_eq!(round2(4.564), 4.56);
        assert_eq!(round2(-0.0), 0.0);
    }
}
