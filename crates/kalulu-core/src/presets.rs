//! Velocità e tonalità salvate con un nome.

use kalulu_data::{Data, Result};
use kalulu_player::SPEED_RANGE;
use serde::{Deserialize, Serialize};

const STORE: &str = "tempo e tono";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub speed: f64,
    pub pitch: f64,
}

pub struct Presets(Data);

impl Presets {
    pub fn new(data: Data) -> Self {
        Self(data)
    }

    pub fn all(&self) -> Result<Vec<Preset>> {
        let mut all: Vec<Preset> = self.0.all(STORE)?.into_iter().map(|p| p.1).collect();
        all.sort_by_key(|p| p.name.to_lowercase());
        Ok(all)
    }

    /// Un nome già usato si sovrascrive. Falso se il nome è vuoto.
    pub fn save(&self, name: &str, speed: f64, pitch: f64) -> Result<bool> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(false);
        }
        let within = |v: f64| v.clamp(SPEED_RANGE.0, SPEED_RANGE.1);
        let preset = Preset {
            name: name.into(),
            speed: within(speed),
            pitch: within(pitch),
        };
        self.0.put(STORE, &name.to_lowercase(), &preset)?;
        Ok(true)
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        self.0.delete(STORE, Some(&name.trim().to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_e_cancella() {
        let presets = Presets::new(Data::in_memory().unwrap());
        assert!(!presets.save(" ", 1.0, 1.0).unwrap());
        presets.save("Notte", 0.8, 0.8).unwrap();
        presets.save("notte ", 9.0, 1.0).unwrap();
        let all = presets.all().unwrap();
        assert_eq!((all.len(), all[0].speed), (1, SPEED_RANGE.1));
        presets.delete("NOTTE").unwrap();
        assert!(presets.all().unwrap().is_empty());
    }
}
