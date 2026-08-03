use serde::{Deserialize, Serialize};

use crate::media::MediaAsset;
use crate::script::ScriptDoc;
use crate::title::Title;
use crate::track::Track;
use crate::transition::Transition;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettings {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub settings: ProjectSettings,
    pub media: Vec<MediaAsset>,
    pub tracks: Vec<Track>,
    pub transitions: Vec<Transition>,
    pub titles: Vec<Title>,
    pub script: ScriptDoc,
}

impl Project {
    pub fn empty(width: u32, height: u32, fps: f64) -> Self {
        Self {
            version: SCHEMA_VERSION,
            settings: ProjectSettings {
                width,
                height,
                fps,
            },
            media: Vec::new(),
            tracks: Vec::new(),
            transitions: Vec::new(),
            titles: Vec::new(),
            script: ScriptDoc {
                prompt: String::new(),
                draft: String::new(),
                shot_list: Vec::new(),
            },
        }
    }
}
