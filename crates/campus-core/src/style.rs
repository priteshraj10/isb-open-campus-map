//! How OSM tags turn into looks: land cover, road widths, building heights.

use crate::osm::{parse_len, Element};

pub fn hex(s: &str) -> [f32; 3] {
    let s = s.trim_start_matches('#');
    let v = u32::from_str_radix(s, 16).unwrap_or(0x888888);
    [
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ]
}

pub fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sport {
    Tennis,
    Basketball,
    Cricket,
    Football,
    Other,
}

/// Ground cover classes, drawn in this order (later ones sit on top).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Campus,
    Dirt,
    Sand,
    Grass,
    Park,
    Wood,
    Rock,
    Pitch(Sport),
    Track,
    Paved,
    Water,
    Pool,
}

impl Area {
    pub fn of(e: &Element) -> Option<Area> {
        let t = |k| e.tag(k).unwrap_or("");
        if e.is("leisure", "swimming_pool") {
            return Some(Area::Pool);
        }
        if t("natural") == "water"
            || !t("water").is_empty()
            || matches!(t("landuse"), "reservoir" | "basin")
            || t("amenity") == "fountain"
        {
            return Some(Area::Water);
        }
        if t("leisure") == "pitch"
            || (t("leisure") == "sports_centre" && !e.tags.contains_key("building"))
        {
            let sport = match t("sport") {
                "tennis" => Sport::Tennis,
                "basketball" => Sport::Basketball,
                "cricket" => Sport::Cricket,
                "soccer" | "football" => Sport::Football,
                "athletics" => return Some(Area::Track),
                _ => Sport::Other,
            };
            return Some(Area::Pitch(sport));
        }
        if t("leisure") == "track" {
            return Some(Area::Track);
        }
        if matches!(t("natural"), "wood" | "scrub" | "heath")
            || matches!(t("landuse"), "forest" | "orchard" | "plant_nursery")
        {
            return Some(Area::Wood);
        }
        if matches!(t("leisure"), "park" | "garden") {
            return Some(Area::Park);
        }
        if matches!(
            t("landuse"),
            "grass" | "meadow" | "recreation_ground" | "village_green" | "greenfield" | "farmland"
        ) || matches!(t("leisure"), "golf_course" | "playground" | "common")
            || t("natural") == "grassland"
        {
            return Some(Area::Grass);
        }
        if t("natural") == "sand" {
            return Some(Area::Sand);
        }
        if matches!(t("natural"), "bare_rock" | "rock" | "scree") {
            return Some(Area::Rock);
        }
        if t("amenity") == "parking"
            || (t("highway") == "pedestrian" && e.is("area", "yes"))
            || t("landuse") == "garages"
        {
            return Some(Area::Paved);
        }
        if matches!(t("landuse"), "construction" | "brownfield" | "quarry") {
            return Some(Area::Dirt);
        }
        if matches!(
            t("amenity"),
            "university" | "college" | "school" | "research_institute"
        ) || t("landuse") == "education"
        {
            return Some(Area::Campus);
        }
        None
    }

    /// (height above ground, sRGB colour)
    pub fn style(self) -> (f32, [f32; 3]) {
        match self {
            Area::Campus => (0.02, hex("#bdb58a")),
            Area::Dirt => (0.03, hex("#b98f68")),
            Area::Sand => (0.035, hex("#d8c49a")),
            Area::Grass => (0.05, hex("#8fae5a")),
            Area::Park => (0.055, hex("#7fa94f")),
            Area::Wood => (0.06, hex("#617f3e")),
            Area::Rock => (0.07, hex("#a39a8c")),
            Area::Pitch(s) => (
                0.08,
                match s {
                    Sport::Tennis => hex("#3f7d6b"),
                    Sport::Basketball => hex("#b7664a"),
                    Sport::Cricket | Sport::Football => hex("#6ea64a"),
                    Sport::Other => hex("#6aa84f"),
                },
            ),
            Area::Track => (0.09, hex("#bf6448")),
            Area::Paved => (0.10, hex("#a7a49d")),
            Area::Water => (0.12, hex("#3f86b5")),
            Area::Pool => (0.13, hex("#39b3d9")),
        }
    }

    /// Trees per 1000 m² when scattering.
    pub fn tree_density(self) -> f64 {
        match self {
            Area::Wood => 9.0,
            Area::Park => 2.2,
            Area::Grass => 1.4,
            Area::Campus => 2.6,
            Area::Dirt => 0.3,
            _ => 0.0,
        }
    }

    /// Ground that blocks trees, boulders and benches.
    pub fn blocks(self) -> bool {
        matches!(
            self,
            Area::Water
                | Area::Pool
                | Area::Pitch(_)
                | Area::Track
                | Area::Paved
                | Area::Rock
                | Area::Sand
        )
    }
}

/// Network classes used by the moving traffic in the viewer.
pub const NET_MAJOR: u8 = 0;
pub const NET_MINOR: u8 = 1;
pub const NET_WALK: u8 = 2;

pub struct RoadStyle {
    pub width: f64,
    pub color: [f32; 3],
    pub y: f32,
    pub net: u8,
}

pub fn road_style(e: &Element) -> Option<RoadStyle> {
    let hw = e.tag("highway")?;
    if e.is("area", "yes")
        || e.is("tunnel", "yes")
        || e.tag("layer").is_some_and(|l| l.starts_with('-'))
    {
        return None;
    }
    let asphalt = hex("#55575c");
    let path = hex("#c9a98a"); // laterite footpaths
    let (w, color, y, net) = match hw {
        "motorway" | "trunk" => (16.0, asphalt, 0.20, NET_MAJOR),
        "primary" => (13.0, asphalt, 0.20, NET_MAJOR),
        "secondary" => (11.0, asphalt, 0.19, NET_MAJOR),
        "tertiary" => (9.0, asphalt, 0.18, NET_MAJOR),
        "residential" | "unclassified" | "living_street" => (7.0, asphalt, 0.17, NET_MINOR),
        "service" if e.is("service", "parking_aisle") => (5.0, hex("#6a6c70"), 0.16, NET_MINOR),
        "service" => (5.5, asphalt, 0.16, NET_MINOR),
        "pedestrian" => (5.0, hex("#cdb79a"), 0.15, NET_WALK),
        "cycleway" => (2.5, hex("#9a6e5c"), 0.14, NET_WALK),
        "footway" | "path" | "bridleway" | "corridor" => (2.2, path, 0.14, NET_WALK),
        "steps" => (2.0, hex("#bfb3a0"), 0.14, NET_WALK),
        "track" => (3.0, hex("#b79a72"), 0.13, NET_WALK),
        _ => return None,
    };
    let width = e
        .tag("width")
        .and_then(parse_len)
        .map(|v| v as f64)
        .filter(|v| *v > 0.5 && *v < 40.0)
        .unwrap_or(w);
    Some(RoadStyle {
        width,
        color,
        y,
        net,
    })
}

pub struct Dims {
    pub height: f32,
    pub min_height: f32,
    pub levels: Option<f32>,
    pub kind: String,
    /// True when the height came from an OSM tag rather than a rule.
    pub mapped: bool,
}

pub const LEVEL_HEIGHT: f32 = 3.5;

pub fn building_dims(e: &Element, area: f64, levels_override: Option<f32>) -> Dims {
    let kind = e.tag("building").unwrap_or("yes").to_string();
    let lv = e.tag("building:levels").and_then(parse_len);
    let min_lv = e.tag("building:min_level").and_then(parse_len);
    let default_levels = match kind.as_str() {
        "dormitory" | "residential" | "apartments" | "hotel" => 4.0,
        "university" | "college" | "school" | "office" | "commercial" | "public" | "academic"
        | "library" => 3.0,
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" => 2.0,
        "garage" | "garages" | "shed" | "hut" | "kiosk" | "toilets" | "service"
        | "transformer_tower" | "cabin" | "guardhouse" | "security_booth" => 1.0,
        _ if area < 80.0 => 1.0,
        _ if area < 450.0 => 2.0,
        _ => 3.0,
    };
    let tagged = e.tag("height").and_then(parse_len);
    let mapped = tagged.is_some() || lv.is_some();
    let levels = lv.or(levels_override);
    let mut h = tagged.unwrap_or(levels.unwrap_or(default_levels) * LEVEL_HEIGHT + 1.2);
    let mut minh = e
        .tag("min_height")
        .and_then(parse_len)
        .or(min_lv.map(|l| l * LEVEL_HEIGHT))
        .unwrap_or(0.0);
    if matches!(kind.as_str(), "roof" | "carport" | "canopy") {
        h = h.clamp(3.5, 6.0);
        minh = minh.max(h - 0.6);
    }
    let h = h.clamp(2.5, 150.0);
    Dims {
        height: h,
        min_height: minh.min(h - 0.3).max(0.0),
        levels,
        kind,
        mapped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn el(tags: &[(&str, &str)]) -> Element {
        Element {
            kind: "way".into(),
            id: 1,
            lat: None,
            lon: None,
            tags: tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            geometry: vec![],
            members: vec![],
        }
    }

    #[test]
    fn classifies_sports_and_water() {
        assert_eq!(
            Area::of(&el(&[("leisure", "pitch"), ("sport", "tennis")])),
            Some(Area::Pitch(Sport::Tennis))
        );
        assert_eq!(Area::of(&el(&[("natural", "water")])), Some(Area::Water));
        assert_eq!(Area::of(&el(&[("leisure", "park")])), Some(Area::Park));
        assert!(Area::Pitch(Sport::Cricket).blocks());
        assert!(!Area::Grass.blocks());
    }

    #[test]
    fn heights_prefer_tags_then_overrides() {
        let d = building_dims(
            &el(&[("building", "yes"), ("height", "20 m")]),
            500.0,
            Some(2.0),
        );
        assert!(d.mapped && (d.height - 20.0).abs() < 1e-3);
        let d = building_dims(&el(&[("building", "yes")]), 300.0, Some(4.0));
        assert!(!d.mapped && (d.height - (4.0 * LEVEL_HEIGHT + 1.2)).abs() < 1e-3);
        let d = building_dims(&el(&[("building", "yes")]), 300.0, None);
        assert!((d.height - (2.0 * LEVEL_HEIGHT + 1.2)).abs() < 1e-3);
    }

    #[test]
    fn roads_have_network_classes() {
        assert_eq!(
            road_style(&el(&[("highway", "footway")])).unwrap().net,
            NET_WALK
        );
        assert_eq!(
            road_style(&el(&[("highway", "primary")])).unwrap().net,
            NET_MAJOR
        );
        assert!(road_style(&el(&[("highway", "footway"), ("tunnel", "yes")])).is_none());
    }
}
