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
