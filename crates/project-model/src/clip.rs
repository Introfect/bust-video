use serde::{Deserialize, Serialize};

use crate::effect::EffectInstance;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub effects: Vec<EffectInstance>,
}
