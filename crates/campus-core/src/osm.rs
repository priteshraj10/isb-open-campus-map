//! Minimal reader for Overpass API JSON (`out geom tags;`).

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Deserialize, Debug)]
pub struct Member {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "ref")]
    pub id: i64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub geometry: Vec<Option<LatLon>>,
}

#[derive(Deserialize, Debug)]
pub struct Element {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i64,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    #[serde(default)]
    pub geometry: Vec<Option<LatLon>>,
    #[serde(default)]
    pub members: Vec<Member>,
}

impl Element {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.get(k).map(|s| s.as_str())
    }
    pub fn is(&self, k: &str, v: &str) -> bool {
        self.tag(k) == Some(v)
    }
    /// Short id in the Stanford Open Campus Map style: `w123`, `r456`, `n789`.
    pub fn short_id(&self) -> String {
        let p = match self.kind.as_str() {
            "way" => 'w',
            "relation" => 'r',
            _ => 'n',
        };
        format!("{p}{}", self.id)
    }
    pub fn points(&self) -> Vec<LatLon> {
        self.geometry.iter().flatten().copied().collect()
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct Osm3s {
    #[serde(default)]
    pub timestamp_osm_base: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct Doc {
    pub elements: Vec<Element>,
    /// Overpass metadata: when the OpenStreetMap snapshot was taken.
    #[serde(default)]
    pub osm3s: Option<Osm3s>,
}

impl Doc {
    pub fn timestamp(&self) -> Option<String> {
        self.osm3s
            .as_ref()
            .and_then(|o| o.timestamp_osm_base.clone())
    }
}

pub fn parse(json: &str) -> Result<Doc, String> {
    serde_json::from_str(json).map_err(|e| format!("OSM JSON: {e}"))
}

/// Parse an OSM length like "12", "12 m", "12.5m", "40'" into metres.
pub fn parse_len(s: &str) -> Option<f32> {
    let s = s.trim();
    let num: String = s
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    let v: f32 = num.parse().ok()?;
    if s.contains('\'') || s.ends_with("ft") {
        Some(v * 0.3048)
    } else {
        Some(v)
    }
}
