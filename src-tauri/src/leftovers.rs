use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::models::{InstalledApp, LeftoverItem, LeftoverKind, RiskLevel};
use crate::safety::{compute_path_size, is_self_protected_path, validate_deletable_path};

/// A directory root scanned for leftover application folders or files.
#[derive(Debug, Clone)]
pub struct SearchRoot {
    pub path: PathBuf,
    pub kind: LeftoverKind,
    pub default_risk: RiskLevel,
    pub label: String,
    /// When true, also check one level inside publisher subdirectories.
    pub recurse_one_level: bool,
}

const STOPWORDS: &[&str] = &[
    "app",
    "apps",
    "application",
    "applications",
    "client",
    "desktop",
    "edition",
    "free",
    "google",
    "inc",
    "intel",
    "linux",
    "lite",
    "llc",
    "ltd",
    "mac",
    "macos",
    "microsoft",
    "mozilla",
    "official",
    "package",
    "player",
    "pro",
    "program",
    "release",
    "setup",
    "software",
    "studio",
    "system",
    "tool",
    "tools",
    "update",
    "updater",
    "utility",
    "viewer",
    "win",
    "win32",
    "win64",
    "windows",
    "x64",
    "x86",
    "arm64",
    "apple",
    "corp",
    "corporation",
    "foundation",
];

fn normalize_token(input: &str) -> String {
    input
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn strip_version_noise(name: &str) -> String {
    let mut cleaned = name.to_string();
    // Strip parenthetical qualifiers such as (x64), (64-bit), (User)
    while let (Some(open), Some(close)) = (cleaned.find('('), cleaned.find(')')) {
        if close > open {
            cleaned.replace_range(open..=close, " ");
        } else {
            break;
        }
    }
    cleaned
        .split_whitespace()
        .filter(|part| {
            let trimmed = part.trim_start_matches(['v', 'V']);
            !trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts normalized matching tokens for an installed application.
///
/// Returns `(exact_ids, name_tokens)`. Short or generic words are excluded to
/// prevent false-positive leftover detection.
pub fn extract_search_tokens(app: &InstalledApp) -> (Vec<String>, Vec<String>) {
    let mut exact_ids = Vec::new();
    let mut name_tokens = Vec::new();
    let mut seen_exact = HashSet::new();
    let mut seen_name = HashSet::new();

    if let Some(bundle_id) = app.bundle_or_package_id.as_deref() {
        let lower = bundle_id.trim().to_ascii_lowercase();
        if lower.len() >= 4
            && !STOPWORDS.contains(&lower.as_str())
            && seen_exact.insert(lower.clone())
        {
            exact_ids.push(lower.clone());
        }
        let norm = normalize_token(bundle_id);
        if norm.len() >= 4 && seen_exact.insert(norm.clone()) {
            exact_ids.push(norm);
        }
        if let Some(last) = bundle_id.rsplit('.').next() {
            let last_norm = normalize_token(last);
            if last_norm.len() >= 4
                && !STOPWORDS.contains(&last_norm.as_str())
                && seen_name.insert(last_norm.clone())
            {
                name_tokens.push(last_norm);
            }
        }
    }

    let stripped = strip_version_noise(&app.name);
    let significant_words: Vec<String> = stripped
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|w| w.to_ascii_lowercase())
        .filter(|w| !w.is_empty() && !STOPWORDS.contains(&w.as_str()))
        .collect();

    let compact_full = normalize_token(&stripped);
    if compact_full.len() >= 4
        && !STOPWORDS.contains(&compact_full.as_str())
        && seen_name.insert(compact_full.clone())
    {
        name_tokens.push(compact_full);
    }

    let compact_significant = significant_words.join("");
    if compact_significant.len() >= 4
        && !STOPWORDS.contains(&compact_significant.as_str())
        && seen_name.insert(compact_significant.clone())
    {
        name_tokens.push(compact_significant);
    }

    (exact_ids, name_tokens)
}

fn entry_matches(
    entry_name: &str,
    exact_ids: &[String],
    name_tokens: &[String],
) -> Option<(&'static str, bool)> {
    let lower = entry_name.to_ascii_lowercase();

    // Strip common plist/desktop extensions before exact comparison
    let stem = lower
        .strip_suffix(".plist")
        .or_else(|| lower.strip_suffix(".desktop"))
        .or_else(|| lower.strip_suffix(".savedstate"))
        .or_else(|| lower.strip_suffix(".lnk"))
        .unwrap_or(&lower);
    let stem_norm = normalize_token(stem);

    for id in exact_ids {
        if stem == id || stem_norm == *id {
            return Some(("Exact package/bundle identifier match", true));
        }
        if id.contains('.') && stem.starts_with(id) {
            return Some(("Prefixed by package/bundle identifier", true));
        }
    }

    for token in name_tokens {
        if stem_norm == *token {
            return Some(("Exact application name match", true));
        }
        // Prefix/contains match only for reasonably specific tokens (>= 6 chars)
        if token.len() >= 6 && (stem_norm.starts_with(token) || stem_norm.contains(token)) {
            return Some(("Application name match", false));
        }
    }

    None
}

/// Scans the given roots for leftover files/folders belonging to `app`.
pub fn scan_directory_candidates(
    search_roots: &[SearchRoot],
    app: &InstalledApp,
    home_dir: Option<&Path>,
) -> Vec<LeftoverItem> {
    let (exact_ids, name_tokens) = extract_search_tokens(app);
    if exact_ids.is_empty() && name_tokens.is_empty() {
        return Vec::new();
    }

    let publisher_norm = normalize_token(&app.publisher);
    let mut seen_paths = HashSet::new();
    let mut items = Vec::new();

    for root in search_roots {
        if !root.path.is_dir() {
            continue;
        }
        let Ok(read_dir) = fs::read_dir(&root.path) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let entry_path = entry.path();
            if is_self_protected_path(&entry_path) {
                continue;
            }
            let entry_name = entry.file_name().to_string_lossy().to_string();
            let entry_norm = normalize_token(&entry_name);

            if let Some((reason_detail, exact)) =
                entry_matches(&entry_name, &exact_ids, &name_tokens)
            {
                maybe_push_item(
                    &mut items,
                    &mut seen_paths,
                    &entry_path,
                    root,
                    exact,
                    reason_detail,
                    home_dir,
                );
                continue;
            }

            // Optionally peek one level inside publisher directories (e.g. AppData\Roaming\Acme\App)
            if root.recurse_one_level
                && entry_path.is_dir()
                && publisher_norm.len() >= 4
                && !STOPWORDS.contains(&publisher_norm.as_str())
                && entry_norm == publisher_norm
            {
                if let Ok(nested_dir) = fs::read_dir(&entry_path) {
                    for nested in nested_dir.flatten() {
                        let nested_path = nested.path();
                        if is_self_protected_path(&nested_path) {
                            continue;
                        }
                        let nested_name = nested.file_name().to_string_lossy().to_string();
                        if let Some((reason_detail, exact)) =
                            entry_matches(&nested_name, &exact_ids, &name_tokens)
                        {
                            maybe_push_item(
                                &mut items,
                                &mut seen_paths,
                                &nested_path,
                                root,
                                exact,
                                reason_detail,
                                home_dir,
                            );
                        }
                    }
                }
            }
        }
    }

    // Sort highest risk last, largest size first within same risk
    items.sort_by(|a, b| {
        let risk_rank = |r: &RiskLevel| match r {
            RiskLevel::Safe => 0,
            RiskLevel::Caution => 1,
            RiskLevel::High => 2,
        };
        risk_rank(&a.risk)
            .cmp(&risk_rank(&b.risk))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
    });

    items
}

fn maybe_push_item(
    items: &mut Vec<LeftoverItem>,
    seen_paths: &mut HashSet<String>,
    candidate: &Path,
    root: &SearchRoot,
    exact_match: bool,
    reason_detail: &str,
    home_dir: Option<&Path>,
) {
    if validate_deletable_path(candidate, home_dir).is_err() {
        return;
    }
    let key = candidate.to_string_lossy().to_string();
    if !seen_paths.insert(key.clone()) {
        return;
    }

    let size_bytes = compute_path_size(candidate);
    let risk = match (&root.default_risk, exact_match) {
        (RiskLevel::High, _) => RiskLevel::High,
        (RiskLevel::Safe, true) => RiskLevel::Safe,
        (RiskLevel::Safe, false) => RiskLevel::Caution,
        (RiskLevel::Caution, true) => RiskLevel::Caution,
        (RiskLevel::Caution, false) => RiskLevel::High,
    };

    let selected_by_default =
        exact_match && matches!(risk, RiskLevel::Safe | RiskLevel::Caution);
    let kind = if candidate.is_file()
        && matches!(root.kind, LeftoverKind::Directory | LeftoverKind::Cache | LeftoverKind::Config)
    {
        if matches!(root.kind, LeftoverKind::Cache | LeftoverKind::Config) {
            root.kind.clone()
        } else {
            LeftoverKind::File
        }
    } else {
        root.kind.clone()
    };

    items.push(LeftoverItem {
        id: Uuid::new_v4().to_string(),
        path: key,
        kind,
        risk,
        size_bytes,
        reason: format!("{} ({})", root.label, reason_detail),
        selected_by_default,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AppSource;
    use std::fs;
    use tempfile::TempDir;

    fn sample_app(name: &str, publisher: &str, bundle_id: Option<&str>) -> InstalledApp {
        InstalledApp {
            id: "test".to_string(),
            name: name.to_string(),
            publisher: publisher.to_string(),
            version: "1.0.0".to_string(),
            install_date: None,
            size_bytes: 0,
            source: AppSource::DesktopEntry,
            install_location: None,
            uninstall_command: None,
            quiet_uninstall_command: None,
            registry_key: None,
            bundle_or_package_id: bundle_id.map(str::to_string),
            desktop_file: None,
            icon_source: None,
            is_system: false,
            is_broken: false,
            broken_reason: None,
            platform: "linux".to_string(),
        }
    }

    #[test]
    fn filters_stopwords_and_matches_specific_leftovers() {
        let temp = TempDir::new().unwrap();
        let home = temp.path().join("home");
        let cfg = home.join(".config");
        let cache = home.join(".cache");
        fs::create_dir_all(cfg.join("acme-notes")).unwrap();
        fs::create_dir_all(cfg.join("microsoft-unrelated")).unwrap();
        fs::create_dir_all(cfg.join("app-other")).unwrap();
        fs::create_dir_all(cache.join("com.acme.notes")).unwrap();
        fs::create_dir_all(cache.join("AcmeCorp/acme-notes")).unwrap();
        fs::write(cfg.join("acme-notes/user.json"), "hello").unwrap();

        let app = sample_app("Microsoft Acme Notes (x64)", "AcmeCorp", Some("com.acme.notes"));
        let roots = vec![
            SearchRoot {
                path: cfg,
                kind: LeftoverKind::Config,
                default_risk: RiskLevel::Caution,
                label: "User config".to_string(),
                recurse_one_level: true,
            },
            SearchRoot {
                path: cache,
                kind: LeftoverKind::Cache,
                default_risk: RiskLevel::Safe,
                label: "User cache".to_string(),
                recurse_one_level: true,
            },
        ];

        let results = scan_directory_candidates(&roots, &app, Some(&home));
        let names: Vec<String> = results
            .iter()
            .map(|r| {
                Path::new(&r.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();

        assert!(names.contains(&"acme-notes".to_string()));
        assert!(names.contains(&"com.acme.notes".to_string()));
        assert!(!names.contains(&"microsoft-unrelated".to_string()));
        assert!(!names.contains(&"app-other".to_string()));
    }

    #[test]
    fn avoids_matching_generic_app_name_only() {
        let app = sample_app("Microsoft App", "Microsoft", None);
        let (exact_ids, name_tokens) = extract_search_tokens(&app);
        assert!(exact_ids.is_empty());
        assert!(!name_tokens.iter().any(|t| t == "microsoft" || t == "app"));
    }

    #[test]
    fn excludes_self_app_dirs_and_never_default_selects_fuzzy_matches() {
        let temp = TempDir::new().unwrap();
        let home = temp.path().join("home");
        let local = home.join("AppData").join("Local");
        let roaming = home.join("AppData").join("Roaming");
        for dir in [
            local.join("AetherTestDemo"),
            roaming.join("AetherTestDemo"),
            local.join("AetherTestDemoCache"),
            local.join("AetherBrokenDemo"),
            local.join("com.hankyleisplay.aetheruninstalltool"),
            local.join("Aether Uninstaller"),
            local.join("hankyleisplay").join("AetherUninstallTool"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }

        let roots = vec![
            SearchRoot {
                path: local.clone(),
                kind: LeftoverKind::Cache,
                default_risk: RiskLevel::Safe,
                label: "Local AppData".to_string(),
                recurse_one_level: true,
            },
            SearchRoot {
                path: roaming.clone(),
                kind: LeftoverKind::Config,
                default_risk: RiskLevel::Caution,
                label: "Roaming AppData".to_string(),
                recurse_one_level: true,
            },
        ];

        let demo_app = sample_app("Aether Test Demo", "Aether Test Lab", Some("AetherTestDemo"));
        let results = scan_directory_candidates(&roots, &demo_app, Some(&home));

        let find_by_parts = |parts: &[&str]| {
            let expected = parts.iter().fold(home.clone(), |acc, p| acc.join(p));
            results.iter().find(|item| Path::new(&item.path) == expected)
        };

        let local_demo = find_by_parts(&["AppData", "Local", "AetherTestDemo"])
            .expect("Local/AetherTestDemo should match");
        assert!(local_demo.selected_by_default);

        let roaming_demo = find_by_parts(&["AppData", "Roaming", "AetherTestDemo"])
            .expect("Roaming/AetherTestDemo should match");
        assert!(roaming_demo.selected_by_default);

        let cache_demo = find_by_parts(&["AppData", "Local", "AetherTestDemoCache"])
            .expect("Local/AetherTestDemoCache should match as fuzzy");
        assert!(cache_demo.reason.contains("Application name match"));
        assert!(!cache_demo.selected_by_default);

        assert!(find_by_parts(&["AppData", "Local", "AetherBrokenDemo"]).is_none());
        assert!(find_by_parts(&["AppData", "Local", "com.hankyleisplay.aetheruninstalltool"]).is_none());
        assert!(find_by_parts(&["AppData", "Local", "Aether Uninstaller"]).is_none());
        assert!(
            find_by_parts(&["AppData", "Local", "hankyleisplay", "AetherUninstallTool"]).is_none()
        );

        // Even an app whose name overlaps with Aether Uninstaller MUST NOT match self folders
        let helper_app = sample_app("Aether Uninstaller Helper", "hankyleisplay", None);
        let helper_results = scan_directory_candidates(&roots, &helper_app, Some(&home));
        assert!(
            !helper_results.iter().any(|item| {
                item.path.contains("com.hankyleisplay.aetheruninstalltool")
                    || item.path.contains("Aether Uninstaller")
                    || item.path.contains("AetherUninstallTool")
            }),
            "self directories must always be excluded from leftovers"
        );
    }
}
