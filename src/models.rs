use serde::{Deserialize, Serialize, Serializer};

fn serialize_clean_f64<S>(val: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if val.is_finite() && val.fract() == 0.0 {
        serializer.serialize_i64(*val as i64)
    } else {
        serializer.serialize_f64(*val)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct CollectionCsvRow {
    pub collection: String,
    pub artist: String,
    pub title: String,
    pub difficulty: String,
    #[serde(serialize_with = "serialize_clean_f64")]
    pub star_rating: f64,
    #[serde(rename = "BPM", serialize_with = "serialize_clean_f64")]
    pub bpm: f64,
    #[serde(rename = "CS", serialize_with = "serialize_clean_f64")]
    pub cs: f64,
    #[serde(rename = "AR", serialize_with = "serialize_clean_f64")]
    pub ar: f64,
    #[serde(rename = "OD", serialize_with = "serialize_clean_f64")]
    pub od: f64,
    #[serde(rename = "HP", serialize_with = "serialize_clean_f64")]
    pub hp: f64,
    pub length: String,
    pub ruleset: String,
    pub status: String,
    #[serde(rename = "BeatmapID")]
    pub beatmap_id: i32,
    #[serde(rename = "BeatmapSetID")]
    pub beatmap_set_id: i32,
    #[serde(rename = "MD5")]
    pub md5: String,
    pub download_link: String,
    pub preview_link: String,
}
