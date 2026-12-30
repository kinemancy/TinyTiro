//! View-model helpers for onboarding, Manage Languages, and setup-only calibration.
//! Shared by both `apps/windows` and `apps/linux` UI shells.

use tinytiro_core::catalog::{Catalog, LanguageEntry, Pack};
use tinytiro_core::CalibrationCandidate;

#[derive(Debug, Clone)]
pub struct PackGroupRow {
    pub pack_id: String,
    pub size_bytes: u64,
    pub primaries: Vec<LanguageRow>,
}

#[derive(Debug, Clone)]
pub struct LanguageRow {
    pub code: String,
    pub name_en: String,
    pub native_name: String,
    pub pack_id: String,
    pub active: bool,
    pub current: bool,
    pub sibling_hint: Option<String>,
    pub variants: Vec<VariantRow>,
}

#[derive(Debug, Clone)]
pub struct VariantRow {
    pub code: String,
    pub name_en: String,
    pub native_name: String,
    pub variant_label: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub enum CalibrationState {
    Idle,
    NeedsModel,
    Recording { elapsed_secs: f32 },
    Analyzing,
    Results {
        sure: bool,
        candidates: Vec<CalibrationCandidate>,
    },
    Error { message: String },
}

/// Human-friendly byte formatter that renders zero as `"0 MB"` (never `"Zero KB"`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 MB".into();
    }
    const MB: f64 = 1_000_000.0;
    const KB: f64 = 1_000.0;
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{:.0} KB", (bytes as f64 / KB).max(1.0))
    }
}

/// Builds a compact sibling hint like `"Also includes Deutsch — 0 MB extra"`.
pub fn sibling_hint(catalog: &Catalog, pack: &Pack, code: &str) -> Option<String> {
    let names: Vec<String> = pack
        .languages
        .iter()
        .filter(|c| !c.eq_ignore_ascii_case(code))
        .map(|c| {
            catalog
                .language(c)
                .map(|l| l.name_en.clone())
                .unwrap_or_else(|| c.clone())
        })
        .collect();
    if names.is_empty() {
        return None;
    }
    let shown: Vec<&str> = names.iter().take(4).map(|s| s.as_str()).collect();
    let suffix = if names.len() > 4 {
        format!(", +{} more", names.len() - 4)
    } else {
        String::new()
    };
    Some(format!(
        "Also includes {}{} — 0 MB extra",
        shown.join(", "),
        suffix
    ))
}

fn matches_query(entry: &LanguageEntry, pack_id: &str, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    entry.code.to_lowercase().contains(q)
        || entry.name_en.to_lowercase().contains(q)
        || entry.native_name.to_lowercase().contains(q)
        || pack_id.to_lowercase().contains(q)
}

/// Returns pack-grouped language rows filtered by English name, native name, code, or pack ID.
pub fn build_pack_rows(
    catalog: &Catalog,
    active_codes: &[String],
    current_code: &str,
    query: &str,
) -> Vec<PackGroupRow> {
    let q = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for pack in &catalog.manifest.packs {
        let mut primaries = Vec::new();
        let entries: Vec<&LanguageEntry> = catalog
            .languages
            .iter()
            .filter(|l| catalog.pack_for(&l.code).map(|p| p.id == pack.id).unwrap_or(false))
            .collect();
        for p in entries.iter().filter(|l| l.primary) {
            let variants: Vec<&LanguageEntry> = entries
                .iter()
                .copied()
                .filter(|v| !v.primary && v.group == p.group)
                .collect();
            let hit = matches_query(p, &pack.id, &q)
                || variants.iter().any(|v| matches_query(v, &pack.id, &q));
            if !hit {
                continue;
            }
            primaries.push(LanguageRow {
                code: p.code.clone(),
                name_en: p.name_en.clone(),
                native_name: p.native_name.clone(),
                pack_id: pack.id.clone(),
                active: active_codes.iter().any(|a| a.eq_ignore_ascii_case(&p.code)),
                current: p.code.eq_ignore_ascii_case(current_code),
                sibling_hint: sibling_hint(catalog, pack, &p.code),
                variants: variants
                    .into_iter()
                    .map(|v| VariantRow {
                        code: v.code.clone(),
                        name_en: v.name_en.clone(),
                        native_name: v.native_name.clone(),
                        variant_label: v.variant_label.clone(),
                        active: active_codes.iter().any(|a| a.eq_ignore_ascii_case(&v.code)),
                    })
                    .collect(),
            });
        }
        if !primaries.is_empty() {
            rows.push(PackGroupRow {
                pack_id: pack.id.clone(),
                size_bytes: pack.size_bytes,
                primaries,
            });
        }
    }
    rows
}

/// Returns true if removing `code` from `active_codes` will also free its pack file.
pub fn removal_frees_pack(catalog: &Catalog, active_codes: &[String], code: &str) -> bool {
    let Some(target_pack) = catalog.pack_for(code) else {
        return false;
    };
    !active_codes.iter().any(|a| {
        !a.eq_ignore_ascii_case(code)
            && catalog
                .pack_for(a)
                .map(|p| p.id == target_pack.id)
                .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinytiro_core::catalog::{embedded_languages, Manifest};

    fn test_catalog() -> Catalog {
        Catalog::new(Manifest::embedded().unwrap(), embedded_languages().unwrap())
    }

    #[test]
    fn formats_bytes_cleanly() {
        assert_eq!(format_bytes(0), "0 MB");
        assert_eq!(format_bytes(714_848), "715 KB");
        assert_eq!(format_bytes(41_200_000), "41.2 MB");
    }

    #[test]
    fn searches_english_and_native_names() {
        let cat = test_catalog();
        let active = vec!["en".to_string()];
        let tr = build_pack_rows(&cat, &active, "en", "türkçe");
        assert!(tr.iter().any(|g| g.pack_id == "tr-az"));
        let ar = build_pack_rows(&cat, &active, "en", "العربية");
        assert_eq!(ar.len(), 1);
        assert!(!ar[0].primaries[0].variants.is_empty());
        assert!(ar[0].primaries[0].sibling_hint.is_some());
    }

    #[test]
    fn removal_frees_pack_only_when_no_sibling_active() {
        let cat = test_catalog();
        let both = vec!["fr".to_string(), "de".to_string()];
        assert!(!removal_frees_pack(&cat, &both, "fr"));
        let only_fr = vec!["fr".to_string(), "en".to_string()];
        assert!(removal_frees_pack(&cat, &only_fr, "fr"));
    }
}
