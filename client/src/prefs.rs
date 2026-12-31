//! What the game remembers on this device.

use mumina_arcade_sdk::client;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub plane: u8,
    /// From 0 to 3.
    pub quality: u8,
    /// Lower it by itself when the pictures come too slowly.
    pub automatic: bool,
    pub music: bool,
    pub sound: bool,
    /// From 0 to 10.
    pub volume: u8,
    pub inside: bool,
    /// How much the view shakes: 0 not at all, 1 half, 2 fully.
    pub shake: u8,
    /// Warnings and the radio speak.
    pub voices: bool,
    /// The upper arrow key pulls the nose up instead of pushing it down.
    pub climb: bool,
    /// The arrow keys say where to go, and the plane does the rest. On phones always.
    pub easy: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            plane: 0,
            quality: 2,
            automatic: true,
            music: true,
            sound: true,
            volume: 7,
            inside: false,
            shake: 2,
            voices: true,
            climb: false,
            easy: false,
        }
    }
}

impl Prefs {
    pub fn load(touch: bool) -> Self {
        client::load("prefs").unwrap_or(Self { quality: if touch { 1 } else { 2 }, ..Self::default() })
    }

    pub fn save(self) {
        if let Err(e) = client::save("prefs", &self) {
            eprintln!("settings are not saved: {e}");
        }
    }
}
