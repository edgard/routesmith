//! Stable evidence for a tour even when its planner cannot be edited or decoded.
//! Stream the JSON into the digest without copying another full coordinate array.
use super::{UNVERIFIED, Value};
use serde::{Serialize, Serializer, ser::SerializeMap};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
enum Scope {
    Tour,
    Resources,
    Nested,
}

struct Stable<'a>(&'a Value, Scope);

impl Serialize for Stable<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Object(object) => {
                let mut map = serializer.serialize_map(None)?;
                for (key, value) in object {
                    // HAL navigation URLs may expire. Keep pagination evidence
                    // and malformed link sections visible to the comparison.
                    if key == "_links" && value.is_object() && value.get("next").is_none() {
                        continue;
                    }
                    let scope = match (self.1, key.as_str()) {
                        // Text and revision are verified on the Route. Only
                        // these top-level fields are exempt, never stop notes.
                        (
                            Scope::Tour,
                            "name"
                            | "description"
                            | "changed_at"
                            | "map_image"
                            | "map_image_preview"
                            | "vector_map_image"
                            | "vector_map_image_preview",
                        ) => continue,
                        (Scope::Tour, "_embedded") => Scope::Resources,
                        // Both detail reads independently check owner identity.
                        (Scope::Resources, "creator") => continue,
                        _ => Scope::Nested,
                    };
                    map.serialize_entry(key, &Stable(value, scope))?;
                }
                map.end()
            }
            Value::Array(values) => {
                serializer.collect_seq(values.iter().map(|value| Stable(value, Scope::Nested)))
            }
            scalar => scalar.serialize(serializer),
        }
    }
}

fn digest(value: Stable<'_>) -> Result<sha2::digest::Output<Sha256>, String> {
    let mut hash = digest_io::IoWrapper(Sha256::new());
    serde_json::to_writer(&mut hash, &value).map_err(|_| UNVERIFIED)?;
    Ok(hash.0.finalize())
}

pub(super) fn metadata(document: &Value) -> Result<[u8; 32], String> {
    if !document.is_object() {
        return Err(UNVERIFIED.into());
    }
    digest(Stable(document, Scope::Tour)).map(Into::into)
}

pub(super) fn timeline(timeline: &Value) -> Result<String, String> {
    let hash = digest(Stable(timeline, Scope::Nested))?;
    Ok(hex::encode(hash))
}

pub(super) fn editable(body: &Value) -> Result<String, String> {
    let hash = digest(Stable(body, Scope::Tour))?;
    Ok(hex::encode(hash))
}
