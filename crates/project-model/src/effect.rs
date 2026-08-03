//! Reserved effect type identifiers for the shared effects registry.

pub const EFFECT_OPACITY: &str = "opacity";
pub const EFFECT_BRIGHTNESS_CONTRAST: &str = "brightness_contrast";
pub const EFFECT_BLUR: &str = "blur";

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectInstance {
    pub id: String,
    pub type_id: String,
    pub enabled: bool,
    pub params: serde_json::Value,
}
