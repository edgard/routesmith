use routesmith_adapters::store::Policy;
use routesmith_domain::{Route, library::Organization, policy::Pair};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Suggestion {
    /// Projected from current account observations, never trusted from cached proposals.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<routesmith_domain::policy::Ownership>,
    pub title: Option<String>,
    pub alternate: Option<String>,
    pub description: Option<String>,
    pub stop: Option<String>,
    pub waypoint: Option<routesmith_domain::Stop>,
    pub reason: String,
    pub protection: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Home {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub radius: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub view: String,
    pub imperial: bool,
    pub home: Option<Home>,
    pub titles: bool,
    pub descriptions: bool,
    pub stops: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic_updates: bool,
    pub notifications: bool,
    pub time: String,
    pub ai: String,
    pub model: String,
    pub analyst: String,
    pub input_rate: Option<f64>,
    pub output_rate: Option<f64>,
    pub overpass: String,
    pub wikidata: String,
    pub agent: String,
    pub geocoder: String,
    pub private_points: bool,
    pub nextgis: bool,
    pub map_path: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disable_online_map: bool,
    pub analyst_input: Option<f64>,
    pub analyst_output: Option<f64>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            view: "list".into(),
            imperial: false,
            home: None,
            titles: true,
            descriptions: true,
            stops: true,
            automatic_updates: false,
            notifications: true,
            time: "08:00".into(),
            ai: "https://api.openai.com/v1".into(),
            model: "gpt-6.3-astra".into(),
            analyst: String::new(),
            input_rate: None,
            output_rate: None,
            overpass: "https://overpass-api.de/api/interpreter".into(),
            wikidata: "https://www.wikidata.org/w/api.php".into(),
            agent: concat!("RoutesmithDesktop/", env!("CARGO_PKG_VERSION")).into(),
            geocoder: String::new(),
            private_points: false,
            nextgis: false,
            map_path: String::new(),
            disable_online_map: false,
            analyst_input: None,
            analyst_output: None,
        }
    }
}

impl Preferences {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.view.as_str(), "list" | "grid" | "map")
            || self.home.as_ref().is_some_and(|h| {
                h.name.trim().is_empty()
                    || h.name.len() > 250
                    || !(h.lat.abs() <= 90. && h.lon.abs() <= 180.)
                    || ![5, 10, 20, 30, 50].contains(&h.radius)
            })
        {
            return Err("Check the opening view, home position and radius.".into());
        }
        if self.time.len() != 5 || chrono::NaiveTime::parse_from_str(&self.time, "%H:%M").is_err() {
            return Err("Use a local time with hours and minutes.".into());
        }
        for s in [&self.ai, &self.overpass, &self.wikidata]
            .into_iter()
            .chain((!self.geocoder.is_empty()).then_some(&self.geocoder))
        {
            let u = Url::parse(s).map_err(|_| "Enter a valid service address.")?;
            // A personal NextGIS link can carry its secret in the path.
            // These four destinations appear in plain text in the desktop UI.
            if u.host_str().is_some_and(|host| {
                let host = host.trim_end_matches('.');
                host == "nextgis.com" || host.ends_with(".nextgis.com")
            }) {
                return Err(
                    "Save personal NextGIS links in Connections using the secure NextGIS field."
                        .into(),
                );
            }
            if u.scheme() != "https"
                || (self.private_points && s == &self.geocoder && public_nominatim(&u))
                || u.host().is_none()
                || !u.username().is_empty()
                || u.password().is_some()
                || u.query().is_some()
                || u.fragment().is_some()
                || s.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(
                    "Use an HTTPS address without credentials, queries or fragments.".into(),
                );
            }
        }
        if self.geocoder.is_empty() && self.private_points {
            return Err("Turn off private point sharing when disabling geocoding.".into());
        }
        if self.model.trim().is_empty()
            || self.agent.trim().is_empty()
            || [&self.model, &self.analyst, &self.agent]
                .iter()
                .any(|s| s.len() > 200 || s.chars().any(char::is_control))
            || [
                self.input_rate,
                self.output_rate,
                self.analyst_input,
                self.analyst_output,
            ]
            .into_iter()
            .flatten()
            .any(|r| !r.is_finite() || r < 0.)
        {
            return Err("Check the model, user agent and nonnegative rates.".into());
        }
        Ok(())
    }
}
impl Preferences {
    pub fn ai_model(&self, analyst: bool) -> &str {
        if analyst && !self.analyst.is_empty() {
            &self.analyst
        } else {
            &self.model
        }
    }

    pub fn ai_models(&self) -> String {
        if self.ai_model(true) == self.model {
            self.model.clone()
        } else {
            format!("{} (analyst), {} (editor)", self.analyst, self.model)
        }
    }

    pub fn ai_rates(&self, analyst: bool) -> (Option<f64>, Option<f64>) {
        if self.ai_model(analyst) != self.model {
            (self.analyst_input, self.analyst_output)
        } else {
            (self.input_rate, self.output_rate)
        }
    }

    pub fn may_geocode(&self, manual: bool, count: usize, private: bool) -> bool {
        let Ok(url) = Url::parse(&self.geocoder) else {
            return false;
        };
        if public_nominatim(&url) {
            !private && manual && (1..=5).contains(&count)
        } else {
            !private || self.private_points
        }
    }
}

pub(crate) fn public_nominatim(url: &Url) -> bool {
    url.host_str().is_some_and(|s| {
        s.trim_end_matches('.') == "nominatim.openstreetmap.org"
            || s.trim_end_matches('.')
                .ends_with(".nominatim.openstreetmap.org")
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Inventory {
    pub routes: Vec<Route>,
    pub refreshed: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Run {
    pub id: String,
    pub at: i64,
    pub source: String,
    pub checked: usize,
    pub archived: usize,
    pub pairs: usize,
    pub status: String,
    pub updated: usize,
    pub deleted: usize,
    pub changes: Vec<crate::mutations::Change>,
    pub parent: Option<String>,
    pub requests: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uncertain_request: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial_cost: Option<f64>,
    /// A model actually used in this run lacked a configured rate at request time.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing_rates: bool,
    pub cost: Option<f64>,
    pub gaps: std::collections::BTreeMap<String, Vec<String>>,
    pub deferred: usize,
    pub proposed: usize,
    pub message: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl Run {
    pub fn local_time(&self) -> Option<chrono::DateTime<chrono::Local>> {
        chrono::DateTime::from_timestamp_millis(self.at).map(|t| t.with_timezone(&chrono::Local))
    }
}

#[derive(Serialize)]
pub struct Snapshot {
    pub stamp: String,
    pub account: String,
    pub version: String,
    pub inventory: Inventory,
    pub organization: Organization,
    pub preferences: Preferences,
    pub policy: Policy,
    pub pairs: Vec<Pair>,
    pub history: Vec<Run>,
    pub data: String,
    pub cache: String,
    pub bytes: u64,
    pub synthetic: bool,
    pub suggestions: std::collections::BTreeMap<String, Suggestion>,
    pub analyzed: Vec<String>,
    #[serde(skip)]
    pub evidence_boundary: Option<i64>,
    pub schedule: crate::schedule::Status,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub account: String,
    pub version: String,
}

/// Disjoint route counts for the currently approved manual batch. A route
/// stays in flight until independent verification has been checkpointed.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ReviewProgress {
    pub verified: usize,
    pub skipped: usize,
    pub failed: usize,
    pub unresolved: usize,
    pub in_flight: usize,
    pub waiting: usize,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Progress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewProgress>,
    pub account: String,
    pub job: String,
    pub sequence: u64,
    pub completed: usize,
    pub total: usize,
    pub finished: bool,
    pub failed: bool,
    pub phase: String,
    pub verified: usize,
}

#[derive(Serialize)]
pub struct Preview {
    pub token: String,
    #[serde(skip)]
    pub export_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_nextgis_links_never_enter_plain_service_preferences() {
        for field in ["ai", "overpass", "wikidata", "geocoder"] {
            for link in [
                "https://nextgis.com/private-overpass-link",
                "https://API.NEXTGIS.COM./private-overpass-link",
            ] {
                let mut value = serde_json::to_value(Preferences::default()).unwrap();
                value[field] = link.into();
                let prefs: Preferences = serde_json::from_value(value).unwrap();
                let error = prefs.validate().unwrap_err();
                assert!(error.contains("NextGIS"));
                assert!(!error.contains("private-overpass-link"));
            }
        }
        let prefs = Preferences {
            overpass: "https://other.example/nextgis.com".into(),
            ..Default::default()
        };
        prefs.validate().unwrap();
    }

    #[test]
    fn no_authority_through_preferences() {
        let mut p = Preferences::default();
        p.validate().unwrap();
        let mut v = serde_json::to_value(&p).unwrap();
        v["enabled"] = true.into();
        assert!(serde_json::from_value::<Preferences>(v).is_err());
        p.input_rate = Some(-1.);
        assert!(p.validate().is_err());
        for u in [
            "http://localhost",
            "https://user@example.com",
            "https://example.com?token=secret",
            "file:///tmp/x",
        ] {
            let p = Preferences {
                ai: u.into(),
                ..Default::default()
            };
            assert!(p.validate().is_err());
        }
    }
}

/// One foreground decision. Account and snapshot version are checked by Scope.
/// Field order is title, description, stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteUpdate {
    /// A closed set even for all-active work: arrivals invalidate rather than join it.
    pub all_active: bool,
    pub ids: std::collections::BTreeSet<String>,
    pub fields: [bool; 3],
    pub automatic: bool,
}

#[test]
fn new_profiles_use_the_current_model_without_changing_saved_models() {
    let defaults = Preferences::default();
    assert_eq!(defaults.model, "gpt-6.3-astra");
    let mut previous = serde_json::to_value(defaults).unwrap();
    assert!(previous.get("disable_online_map").is_none());
    previous["model"] = "gpt-4.1-mini".into();
    let mut restored: Preferences = serde_json::from_value(previous).unwrap();
    assert_eq!(restored.model, "gpt-4.1-mini");
    assert!(!restored.disable_online_map);
    restored.disable_online_map = true;
    let saved = serde_json::to_vec(&restored).unwrap();
    assert!(
        serde_json::from_slice::<Preferences>(&saved)
            .unwrap()
            .disable_online_map
    );
}
