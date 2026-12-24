//! I nomi che l'utente dà agli artisti, al posto di quelli del catalogo.

use crate::{Data, Result};
use kalulu_youtube::pages::ArtistRef;
use std::collections::{HashMap, HashSet};

const SPACE: &str = "artist_alias";

/// Codice dell'artista, o `name:` e il nome, con il nome da mostrare. Come in Meld.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aliases(HashMap<String, String>);

fn key(name: &str) -> String {
    format!("name:{name}")
}

impl Aliases {
    /// Il nome da mostrare. Un nome cambiato più volte si segue fino in fondo.
    pub fn resolve(&self, id: Option<&str>, name: &str) -> String {
        let own = id.and_then(|id| self.0.get(id));
        let mut shown = own.or_else(|| self.0.get(&key(name))).map_or(name, |n| n);
        let mut seen = HashSet::from([shown]);
        while let Some(next) = self.0.get(&key(shown)) {
            if !seen.insert(next) {
                break;
            }
            shown = next;
        }
        shown.into()
    }

    /// I nomi di un brano, pronti da scrivere.
    pub fn names(&self, artists: &[ArtistRef]) -> String {
        let names: Vec<_> = artists
            .iter()
            .map(|a| self.resolve(a.id.as_deref(), &a.name))
            .collect();
        names.join(", ")
    }

    /// `name` è quello che si vede adesso: chi già lo usava segue il nome nuovo.
    pub fn rename(&mut self, id: &str, name: &str, new: &str) {
        let using = self.0.iter().filter(|(_, v)| *v == name);
        let mut keys: Vec<String> = using.map(|(k, _)| k.clone()).collect();
        keys.extend([id.to_string(), key(name)]);
        self.0
            .extend(keys.into_iter().map(|k| (k, new.trim().to_string())));
    }

    /// Torna al nome vero, togliendo tutti i passaggi collegati.
    pub fn clear(&mut self, id: &str, name: &str) {
        let mut keys = HashSet::from([id.to_string(), key(name)]);
        let mut names = HashSet::from([name.to_string()]);
        loop {
            let before = keys.len() + names.len();
            for (k, value) in &self.0 {
                let from = k.strip_prefix("name:");
                if keys.contains(k)
                    || from.is_some_and(|n| names.contains(n))
                    || names.contains(value)
                {
                    keys.insert(k.clone());
                    names.insert(value.clone());
                    names.extend(from.map(String::from));
                }
            }
            if keys.len() + names.len() == before {
                break;
            }
        }
        self.0.retain(|k, _| !keys.contains(k));
    }
}

impl Data {
    pub fn aliases(&self) -> Result<Aliases> {
        Ok(Aliases(self.all::<String>(SPACE)?.into_iter().collect()))
    }

    pub fn set_aliases(&self, aliases: &Aliases) -> Result<()> {
        self.delete(SPACE, None)?;
        for (key, name) in &aliases.0 {
            self.put(SPACE, key, name)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomi_degli_artisti() {
        let data = Data::in_memory().unwrap();
        let mut aliases = data.aliases().unwrap();
        assert_eq!(aliases.resolve(Some("UC1"), "Prince"), "Prince");
        aliases.rename("UC1", "Prince", "Il Principe");
        aliases.rename("UC1", "Il Principe", " TAFKAP ");
        assert_eq!(aliases.resolve(Some("UC1"), "Prince"), "TAFKAP");
        assert_eq!(aliases.resolve(None, "Prince"), "TAFKAP");
        assert_eq!(aliases.resolve(Some("UC2"), "Altro"), "Altro");
        data.set_aliases(&aliases).unwrap();
        assert_eq!(data.aliases().unwrap(), aliases);
        aliases.clear("UC1", "TAFKAP");
        assert_eq!(aliases, Aliases::default());
        // Un giro di nomi non blocca niente.
        aliases.rename("a", "Uno", "Due");
        aliases.0.insert(key("Due"), "Uno".into());
        assert_eq!(aliases.resolve(None, "Uno"), "Uno");
    }
}
