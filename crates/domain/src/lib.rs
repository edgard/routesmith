use serde::{Deserialize, Serialize};

pub mod library;
pub mod policy;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub id: String,
    pub revision: String,
    pub title: String,
    pub sport: String,
    pub place: String,
    pub visibility: String,
    pub distance: f64,
    pub ascent: f64,
    pub description: String,
    pub segments: Vec<Vec<Point>>,
    /// Commits to both independent height series, including gaps. A provider
    /// can report different elevations in its planner and its GPX export.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elevation_fingerprint: Option<[u8; 32]>,
    /// A locked or omitted path is not a verified empty itinerary.
    #[serde(
        default,
        alias = "listing_only",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub itinerary_unavailable: bool,
    pub stops: Vec<Stop>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
}
