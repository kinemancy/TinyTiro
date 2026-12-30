use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const EMBEDDED_MANIFEST: &str = include_str!("../../catalog/manifest.json");
pub const EMBEDDED_LANGUAGES: &str = include_str!("../../catalog/languages.json");
pub const MANIFEST_SCHEMA: u32 = 1;
pub const LANGUAGES_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TinyasrPin {
    pub commit: String,
    pub c_api: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedFile {
    pub id: String,
    pub file: String,
    pub archive: String,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub file: String,
    pub archive: String,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    #[serde(default)]
    pub size_bytes: u64,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub tinyasr: TinyasrPin,
    pub base_url: String,
    pub shared: Vec<SharedFile>,
    pub packs: Vec<Pack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageEntry {
    pub code: String,
    pub name_en: String,
    pub native_name: String,
    pub group: String,
    pub primary: bool,
    pub variant_label: Option<String>,
    /// Optional canonical pack when a code appears in several packs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| format!("invalid manifest JSON: {e}"))?;
        if m.schema != MANIFEST_SCHEMA {
            return Err(format!("unsupported manifest schema {} (expected {MANIFEST_SCHEMA})", m.schema));
        }
        if m.packs.is_empty() {
            return Err("manifest has no packs".into());
        }
        Ok(m)
    }

    pub fn load(path: &Path) -> Result<Manifest, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("could not read manifest {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn embedded() -> Result<Manifest, String> {
        Self::parse(EMBEDDED_MANIFEST)
    }

    pub fn pack_for_code(&self, code: &str) -> Option<&Pack> {
        self.packs.iter().find(|p| p.languages.iter().any(|c| c.eq_ignore_ascii_case(code)))
    }

    pub fn pack(&self, id: &str) -> Option<&Pack> {
        self.packs.iter().find(|p| p.id == id)
    }

    pub fn shared(&self, id: &str) -> Option<&SharedFile> {
        self.shared.iter().find(|s| s.id == id)
    }
}

pub fn parse_languages(text: &str) -> Result<Vec<LanguageEntry>, String> {
    let langs: Vec<LanguageEntry> =
        serde_json::from_str(text).map_err(|e| format!("invalid languages.json: {e}"))?;
    let mut seen = std::collections::HashSet::new();
    for l in &langs {
        if !seen.insert(l.code.clone()) {
            return Err(format!("duplicate language code {} in languages.json", l.code));
        }
    }
    Ok(langs)
}

pub fn embedded_languages() -> Result<Vec<LanguageEntry>, String> {
    parse_languages(EMBEDDED_LANGUAGES)
}

/// Immutable in-memory catalogue combining generated manifest and curated names.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub manifest: Manifest,
    pub languages: Vec<LanguageEntry>,
    by_code: HashMap<String, usize>,
}

impl Catalog {
    pub fn new(manifest: Manifest, languages: Vec<LanguageEntry>) -> Catalog {
        let mut by_code = HashMap::new();
        for (i, l) in languages.iter().enumerate() {
            by_code.insert(l.code.to_ascii_lowercase(), i);
        }
        Catalog { manifest, languages, by_code }
    }

    pub fn embedded() -> Result<Catalog, String> {
        Ok(Catalog::new(Manifest::embedded()?, embedded_languages()?))
    }

    pub fn language(&self, code: &str) -> Option<&LanguageEntry> {
        self.by_code.get(&code.to_ascii_lowercase()).map(|i| &self.languages[*i])
    }

    pub fn pack_for(&self, code: &str) -> Option<&Pack> {
        if let Some(l) = self.language(code) {
            if let Some(preferred) = &l.pack {
                if let Some(p) = self.manifest.pack(preferred) {
                    if p.languages.iter().any(|c| c.eq_ignore_ascii_case(&l.code)) {
                        return Some(p);
                    }
                }
            }
            // Prefer a standalone pack named after the language code.
            if let Some(p) = self.manifest.pack(&l.code) {
                if p.languages.iter().any(|c| c.eq_ignore_ascii_case(&l.code)) {
                    return Some(p);
                }
            }
            if let Some(p) = self.manifest.pack_for_code(&l.code) {
                return Some(p);
            }
        }
        self.manifest.pack_for_code(code)
    }

    /// Resolve a code to its canonical spelling as found in the manifest/curated list.
    pub fn canonical_code(&self, code: &str) -> Option<String> {
        if let Some(l) = self.language(code) {
            return Some(l.code.clone());
        }
        for p in &self.manifest.packs {
            if let Some(c) = p.languages.iter().find(|c| c.eq_ignore_ascii_case(code)) {
                return Some(c.clone());
            }
        }
        None
    }

    pub fn primary_for_group(&self, group: &str) -> Option<&LanguageEntry> {
        self.languages.iter().find(|l| l.group == group && l.primary)
    }

    /// All codes belonging to a language group, primary first.
    pub fn group_codes(&self, group: &str) -> Vec<&LanguageEntry> {
        let mut v: Vec<&LanguageEntry> = self.languages.iter().filter(|l| l.group == group).collect();
        v.sort_by_key(|l| (!l.primary, l.code.clone()));
        v
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut errors = Vec::new();
        let mut manifest_codes = std::collections::BTreeSet::new();
        for p in &self.manifest.packs {
            for c in &p.languages {
                manifest_codes.insert(c.clone());
                if self.language(c).is_none() {
                    errors.push(format!("manifest pack {} language {} missing from languages.json", p.id, c));
                }
            }
        }
        for l in &self.languages {
            if let Some(preferred) = &l.pack {
                match self.manifest.pack(preferred) {
                    Some(p) if p.languages.iter().any(|c| c == &l.code) => {}
                    Some(_) => errors.push(format!("language {} prefers pack {preferred} that lacks it", l.code)),
                    None => errors.push(format!("language {} prefers unknown pack {preferred}", l.code)),
                }
            }
        }
        for l in &self.languages {
            if !manifest_codes.contains(&l.code) {
                errors.push(format!("curated language {} is not in any manifest pack", l.code));
            }
            if self.manifest.pack_for_code(&l.code).is_none() {
                errors.push(format!("no pack maps to curated language {}", l.code));
            }
        }
        let mut groups: HashMap<&str, usize> = HashMap::new();
        for l in &self.languages {
            if l.primary {
                *groups.entry(l.group.as_str()).or_default() += 1;
            }
        }
        for l in &self.languages {
            if !groups.contains_key(l.group.as_str()) {
                errors.push(format!("language group {} has no primary code", l.group));
            }
        }
        for (g, n) in groups {
            if n != 1 {
                errors.push(format!("language group {g} has {n} primary codes"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}
