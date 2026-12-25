use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};

/// Helper so PowerShell JSON `null` fields deserialize to `T::default()`.
fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Parsed metadata from a macOS `.app/Contents/Info.plist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacBundleMeta {
    pub name: String,
    pub bundle_id: Option<String>,
    pub version: String,
    pub publisher: String,
    pub icon_file: Option<String>,
}

/// Parsed metadata from a Linux `.desktop` entry file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntryMeta {
    pub path: String,
    pub name: String,
    pub exec: String,
    pub try_exec: Option<String>,
    pub icon: Option<String>,
    pub entry_type: String,
    pub no_display: bool,
    pub hidden: bool,
    pub categories: Vec<String>,
    pub startup_wm_class: Option<String>,
    pub flatpak_id: Option<String>,
    pub snap_name: Option<String>,
}

/// Parsed record from `dpkg-query`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpkgRecord {
    pub package: String,
    pub version: String,
    pub size_bytes: u64,
    pub maintainer: String,
    pub status: String,
    pub priority: String,
}

/// Parsed record from `flatpak list --app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakRecord {
    pub name: String,
    pub app_id: String,
    pub version: String,
    pub origin: String,
    pub size_bytes: u64,
}

/// Parsed record from `snap list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapRecord {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub notes: String,
}

/// Parsed metadata from a Windows `AppxManifest.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppxManifestMeta {
    pub display_name: Option<String>,
    pub publisher_display_name: Option<String>,
    pub logo_paths: Vec<String>,
    pub app_list_entry_none: bool,
}

/// Parsed record from Windows `Get-AppxPackage`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppxRecord {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub package_full_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub package_family_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub publisher_id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub publisher: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub version: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub install_location: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub is_framework: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub non_removable: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub signature_kind: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub is_resource_package: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub start_app_name: String,
}

/// Single-pass `%ENV%` expander supporting arbitrary variable names and repeated occurrences.
pub fn expand_all_env_vars_with<F>(raw: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = raw[i + 1..].find('%') {
                let end = i + 1 + rel_end;
                let var_name = &raw[i + 1..end];
                let valid_name = !var_name.is_empty()
                    && var_name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'(' | b')'));
                if valid_name {
                    if let Some(val) = lookup(var_name) {
                        out.push_str(&val);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn lookup_env_case_insensitive(name: &str) -> Option<String> {
    std::env::var(name).ok().or_else(|| {
        std::env::vars()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    })
}

/// Normalizes a Windows registry path by trimming whitespace, stripping surrounding
/// quotes, and expanding all `%ENV%` placeholders.
pub fn normalize_windows_path(raw: &str) -> String {
    let stripped = raw.trim().trim_matches('"').trim();
    if stripped.is_empty() {
        return String::new();
    }
    let expanded = expand_all_env_vars_with(stripped, lookup_env_case_insensitive);
    expanded.trim().trim_matches('"').trim().to_string()
}

/// Parses a Windows `DisplayIcon` registry value such as `"C:\Program Files\App\app.exe",0`
/// or `C:\App\icon.ico,-101` into a clean file path.
pub fn parse_windows_icon_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Remove quotes around whole string first, then strip optional trailing ",<index>"
    let unquoted = if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end_q) = rest.find('"') {
            rest[..end_q].trim().to_string()
        } else {
            rest.trim().to_string()
        }
    } else {
        trimmed.to_string()
    };

    let without_index = match unquoted.rsplit_once(',') {
        Some((head, idx)) => {
            let idx_trim = idx.trim();
            let is_numeric_idx = !idx_trim.is_empty()
                && idx_trim
                    .trim_start_matches('-')
                    .bytes()
                    .all(|b| b.is_ascii_digit());
            let head_lower = head.trim().to_ascii_lowercase();
            if is_numeric_idx
                || head_lower.ends_with(".exe")
                || head_lower.ends_with(".ico")
                || head_lower.ends_with(".dll")
            {
                head.trim()
            } else {
                unquoted.as_str()
            }
        }
        None => unquoted.as_str(),
    };

    let normalized = normalize_windows_path(without_index);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Converts a Windows registry `InstallDate` (`YYYYMMDD`) into ISO `YYYY-MM-DD`.
pub fn parse_windows_install_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 8 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: u32 = trimmed[0..4].parse().ok()?;
    let month: u32 = trimmed[4..6].parse().ok()?;
    let day: u32 = trimmed[6..8].parse().ok()?;
    if !(1990..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

const WIN_EXEC_EXTENSIONS: &[&str] = &[".exe", ".msi", ".bat", ".cmd", ".vbs", ".msc"];

fn find_exec_ext_boundary(input: &str) -> Option<usize> {
    let lower = input.to_ascii_lowercase();
    let mut best: Option<usize> = None;

    for ext in WIN_EXEC_EXTENSIONS {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(ext) {
            let idx = search_from + rel;
            let end = idx + ext.len();
            let valid_boundary = end == input.len() || input.as_bytes()[end].is_ascii_whitespace();
            if valid_boundary {
                best = Some(match best {
                    Some(prev) => prev.min(end),
                    None => end,
                });
                break;
            }
            search_from = end;
        }
    }

    best
}

/// Parses a Windows uninstall command string into `(program, args)`.
/// Expands `%ENV%` placeholders first, handles quoted paths (including quotes wrapping
/// both path and arguments), and matches `.exe`/`.msi`/`.bat`/`.cmd`/`.vbs`/`.msc`.
pub fn parse_uninstall_command(cmd: &str) -> Option<(String, Vec<String>)> {
    let expanded = expand_all_env_vars_with(cmd.trim(), lookup_env_case_insensitive);
    let trimmed = expanded.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('"') {
        let end_quote = rest.find('"')?;
        let inner = rest[..end_quote].trim();
        let tail = rest[end_quote + 1..].trim();
        if let Some(split_at) = find_exec_ext_boundary(inner) {
            if split_at < inner.len() && tail.is_empty() {
                let program = inner[..split_at].trim().to_string();
                let mut args = split_windows_args(inner[split_at..].trim());
                args.extend(split_windows_args(tail));
                return Some((program, args));
            }
        }
        return Some((inner.to_string(), split_windows_args(tail)));
    }

    if let Some(split_at) = find_exec_ext_boundary(trimmed) {
        let program = trimmed[..split_at].trim().to_string();
        let tail = trimmed[split_at..].trim();
        return Some((program, split_windows_args(tail)));
    }

    let parts = split_windows_args(trimmed);
    if parts.is_empty() {
        return None;
    }
    let program = parts[0].clone();
    let args = parts[1..].to_vec();
    Some((program, args))
}

/// Swaps `\Program Files (x86)\` <-> `\Program Files\` (preserving separators) for
/// WOW6432Node stale registry entries.
pub fn mirror_program_files_path(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    if let Some(pos) = lower.find("program files (x86)") {
        let end = pos + "program files (x86)".len();
        return Some(format!("{}Program Files{}", &path[..pos], &path[end..]));
    }
    if let Some(pos) = lower.find("program files") {
        let end = pos + "program files".len();
        let next = path.as_bytes().get(end).copied();
        if matches!(next, Some(b'\\') | Some(b'/') | None) {
            return Some(format!(
                "{}Program Files (x86){}",
                &path[..pos],
                &path[end..]
            ));
        }
    }
    None
}

fn is_windows_absolute_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/'))
        || path.starts_with(r"\\")
        || path.starts_with('/')
}

fn join_windows_like_path(base: &str, rel: &str) -> PathBuf {
    let sep = if base.contains('\\') { '\\' } else { '/' };
    let clean_base = base.trim_end_matches(['\\', '/']);
    let clean_rel = rel.trim_start_matches(['\\', '/']);
    let mut joined = clean_base.to_string();
    joined.push(sep);
    if sep == '\\' {
        joined.push_str(&clean_rel.replace('/', "\\"));
    } else {
        joined.push_str(&clean_rel.replace('\\', "/"));
    }
    PathBuf::from(joined)
}

/// Normalizes a Windows uninstaller executable path, resolving relative paths against
/// `install_location` and checking mirrored `Program Files` paths if the file is missing.
pub fn resolve_windows_uninstaller_path(program: &str, install_location: Option<&str>) -> String {
    let norm = normalize_windows_path(program);
    if norm.is_empty() {
        return norm;
    }

    if is_windows_absolute_path(&norm) {
        if Path::new(&norm).is_file() {
            return norm;
        }
        if let Some(mirrored) = mirror_program_files_path(&norm) {
            if Path::new(&mirrored).is_file() {
                return mirrored;
            }
        }
        return norm;
    }

    if let Some(loc_raw) = install_location {
        let loc = normalize_windows_path(loc_raw);
        if !loc.is_empty() {
            let joined = join_windows_like_path(&loc, &norm);
            if joined.is_file() {
                return joined.to_string_lossy().to_string();
            }
            if let Some(mirrored_loc) = mirror_program_files_path(&loc) {
                let mirrored_joined = join_windows_like_path(&mirrored_loc, &norm);
                if mirrored_joined.is_file() {
                    return mirrored_joined.to_string_lossy().to_string();
                }
            }
            if norm.contains(['\\', '/']) {
                return joined.to_string_lossy().to_string();
            }
        }
    }

    norm
}

/// Returns true for shared Windows host executables that should not be used
/// for app icons or broken-path heuristics.
pub fn is_generic_windows_host(program: &str) -> bool {
    let file_name = program
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    matches!(
        file_name.as_str(),
        "msiexec.exe"
            | "msiexec"
            | "rundll32.exe"
            | "rundll32"
            | "cmd.exe"
            | "cmd"
            | "powershell.exe"
            | "powershell"
            | "pwsh.exe"
            | "explorer.exe"
    )
}

/// Returns true if `raw` is a GUID / UUID string (with or without surrounding `{}`).
pub fn is_guid_like(raw: &str) -> bool {
    let mut s = raw.trim();
    if let Some(inner) = s.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
        s = inner.trim();
    }
    if s.len() != 36 {
        return false;
    }
    s.bytes().enumerate().all(|(idx, b)| {
        if matches!(idx, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    })
}

fn extract_dn_field(dn: &str, key: &str) -> Option<String> {
    let target = format!("{key}=");
    for (idx, _) in dn.char_indices() {
        let at_segment_start = idx == 0 || matches!(dn.as_bytes()[idx - 1], b',' | b';' | b' ');
        if at_segment_start
            && dn.len() >= idx + target.len()
            && dn[idx..idx + target.len()].eq_ignore_ascii_case(&target)
        {
            let rest = &dn[idx + target.len()..];
            let val = if let Some(after_q) = rest.strip_prefix('"') {
                after_q.split('"').next().unwrap_or("").trim()
            } else {
                rest.split(',').next().unwrap_or("").trim()
            };
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Extracts a human-readable publisher name from an X.509 distinguished name
/// such as `CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, C=US`.
pub fn clean_x509_publisher(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if !trimmed.contains('=') {
        return if is_guid_like(trimmed) {
            String::new()
        } else {
            trimmed.to_string()
        };
    }

    if let Some(cn) = extract_dn_field(trimmed, "CN") {
        if !is_guid_like(&cn) {
            return cn;
        }
    }
    if let Some(org) = extract_dn_field(trimmed, "O") {
        if !is_guid_like(&org) {
            return org;
        }
    }
    String::new()
}

fn unescape_xml_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn clean_manifest_display_value(raw: &str) -> Option<String> {
    let unescaped = unescape_xml_entities(raw.trim());
    let val = unescaped.trim();
    if val.is_empty() {
        return None;
    }
    let lower = val.to_ascii_lowercase();
    if lower.starts_with("ms-resource:") || val.starts_with("@{") || is_guid_like(val) {
        return None;
    }
    Some(val.to_string())
}

fn extract_xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open_prefix = format!("<{tag}");
    let close_tag = format!("</{tag}>");
    let lower = xml.to_ascii_lowercase();
    let open_lower = open_prefix.to_ascii_lowercase();
    let close_lower = close_tag.to_ascii_lowercase();

    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&open_lower) {
        let start = search_from + rel;
        let after_name = start + open_lower.len();
        let next_byte = lower.as_bytes().get(after_name).copied();
        if !matches!(next_byte, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n')) {
            search_from = after_name;
            continue;
        }
        let Some(rel_gt) = xml[after_name..].find('>') else {
            break;
        };
        let content_start = after_name + rel_gt + 1;
        if xml[..content_start].ends_with("/>") {
            search_from = content_start;
            continue;
        }
        let Some(rel_close) = lower[content_start..].find(&close_lower) else {
            break;
        };
        let content = xml[content_start..content_start + rel_close].trim();
        return Some(unescape_xml_entities(content));
    }
    None
}

fn extract_xml_attr(xml: &str, attr: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("{}=", attr.to_ascii_lowercase());
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let start = search_from + rel;
        let valid_prev = start == 0
            || matches!(
                lower.as_bytes()[start - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'<'
            );
        if !valid_prev {
            search_from = start + needle.len();
            continue;
        }
        let val_start = start + needle.len();
        let quote = xml.as_bytes().get(val_start).copied();
        if matches!(quote, Some(b'"') | Some(b'\'')) {
            let q = quote.unwrap() as char;
            let rest = &xml[val_start + 1..];
            if let Some(end_q) = rest.find(q) {
                let raw_val = rest[..end_q].trim();
                if !raw_val.is_empty() {
                    return Some(unescape_xml_entities(raw_val));
                }
            }
        }
        search_from = val_start;
    }
    None
}

fn push_unique_logo(list: &mut Vec<String>, candidate: Option<String>) {
    if let Some(path) = candidate {
        let trimmed = path.trim();
        if !trimmed.is_empty() && !list.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
            list.push(trimmed.to_string());
        }
    }
}

/// Parses key metadata from a Windows `AppxManifest.xml` without pulling an XML crate.
pub fn parse_appx_manifest_xml(xml: &str) -> AppxManifestMeta {
    let properties_slice = {
        let lower = xml.to_ascii_lowercase();
        if let Some(start) = lower.find("<properties>") {
            let body_start = start + "<properties>".len();
            lower[body_start..]
                .find("</properties>")
                .map(|rel_end| &xml[body_start..body_start + rel_end])
                .unwrap_or(&xml[body_start..])
        } else {
            xml
        }
    };

    let display_name = extract_xml_tag_text(properties_slice, "DisplayName")
        .and_then(|s| clean_manifest_display_value(&s))
        .or_else(|| {
            extract_xml_attr(xml, "DisplayName").and_then(|s| clean_manifest_display_value(&s))
        });

    let publisher_display_name = extract_xml_tag_text(properties_slice, "PublisherDisplayName")
        .and_then(|s| clean_manifest_display_value(&s));

    let mut logo_paths = Vec::new();
    push_unique_logo(&mut logo_paths, extract_xml_attr(xml, "Square44x44Logo"));
    push_unique_logo(&mut logo_paths, extract_xml_attr(xml, "Square150x150Logo"));
    push_unique_logo(&mut logo_paths, extract_xml_tag_text(properties_slice, "Logo"));
    if logo_paths.is_empty() {
        push_unique_logo(&mut logo_paths, extract_xml_tag_text(xml, "Logo"));
    }

    let app_list_entry_none = extract_xml_attr(xml, "AppListEntry")
        .map(|v| v.eq_ignore_ascii_case("none"))
        .unwrap_or(false);

    AppxManifestMeta {
        display_name,
        publisher_display_name,
        logo_paths,
        app_list_entry_none,
    }
}

fn score_mrt_asset_name(lower_stem: &str) -> Option<u32> {
    if lower_stem.contains("contrast-white") || lower_stem.contains("contrast-black") {
        return None;
    }
    let has_unplated = lower_stem.contains("altform-unplated");
    let mut score = 10u32;

    if lower_stem.contains("targetsize-48") {
        score = if has_unplated { 180 } else { 140 };
    } else if lower_stem.contains("targetsize-64") {
        score = if has_unplated { 178 } else { 138 };
    } else if lower_stem.contains("targetsize-96") {
        score = if has_unplated { 176 } else { 136 };
    } else if lower_stem.contains("targetsize-256") {
        score = if has_unplated { 150 } else { 125 };
    } else if lower_stem.contains("scale-200") {
        score = 110;
    } else if lower_stem.contains("scale-150") {
        score = 105;
    } else if lower_stem.contains("scale-125") {
        score = 95;
    } else if lower_stem.contains("scale-100") {
        score = 90;
    } else if lower_stem.contains("scale-400") {
        score = 80;
    } else if lower_stem.contains("targetsize-32") {
        score = 70;
    } else if lower_stem.contains("targetsize-24") {
        score = 60;
    } else if lower_stem.contains("targetsize-16") {
        score = 40;
    }

    Some(score)
}

fn join_relative_segments(base: &Path, rel: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for seg in rel.replace('\\', "/").split('/') {
        let s = seg.trim();
        if !s.is_empty() && s != "." && s != ".." {
            out.push(s);
        }
    }
    out
}

/// Resolves an Appx manifest logo reference (including MRT scale/targetsize variants)
/// to a real image file on disk. Never returns a directory.
pub fn resolve_appx_logo_file(install_dir: &Path, logo_paths: &[String]) -> Option<PathBuf> {
    if !install_dir.is_dir() {
        return None;
    }

    for rel in logo_paths {
        let exact = join_relative_segments(install_dir, rel);
        if exact.is_file() {
            return Some(exact);
        }

        let Some(parent) = exact.parent() else {
            continue;
        };
        let Some(stem) = exact.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(ext) = exact.extension().and_then(|e| e.to_str()) else {
            continue;
        };

        let stem_lower = stem.to_ascii_lowercase();
        let stem_dot = format!("{stem_lower}.");
        let ext_lower = ext.to_ascii_lowercase();

        let Ok(entries) = fs::read_dir(parent) else {
            continue;
        };

        let mut best: Option<(u32, u64, PathBuf)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if file_ext != ext_lower {
                continue;
            }
            let file_stem_lower = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if file_stem_lower != stem_lower && !file_stem_lower.starts_with(&stem_dot) {
                continue;
            }
            let Some(score) = score_mrt_asset_name(&file_stem_lower) else {
                continue;
            };
            let size = path.metadata().map(|m| m.len()).unwrap_or(0);
            if size == 0 {
                continue;
            }
            let is_better = match &best {
                None => true,
                Some((best_score, best_size, _)) => {
                    score > *best_score || (score == *best_score && size > *best_size)
                }
            };
            if is_better {
                best = Some((score, size, path));
            }
        }

        if let Some((_, _, path)) = best {
            return Some(path);
        }
    }

    None
}

/// Returns true if the Windows installation path resides under `Windows\SystemApps`
/// or another core `C:\Windows\*` OS directory.
pub fn is_windows_system_install_dir(install_location: &str) -> bool {
    let lower = install_location.trim().replace('\\', "/").to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.contains(":/windows/systemapps") || lower.contains("/windows/systemapps/") {
        return true;
    }
    let bytes = lower.as_bytes();
    bytes.len() >= 11
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && lower[2..].starts_with("/windows/")
}

/// Determines whether an Appx/Store package should be classified as a system component.
pub fn is_system_appx(
    rec: &AppxRecord,
    manifest: Option<&AppxManifestMeta>,
    resolved_display_name: Option<&str>,
) -> bool {
    if rec.is_framework
        || rec.non_removable
        || rec.is_resource_package
        || rec.signature_kind.eq_ignore_ascii_case("System")
        || is_windows_system_install_dir(&rec.install_location)
        || is_guid_like(&rec.name)
    {
        return true;
    }
    if let Some(name) = resolved_display_name {
        if is_guid_like(name) {
            return true;
        }
    } else {
        return true;
    }
    manifest.map(|m| m.app_list_entry_none).unwrap_or(false)
}

const EXCLUDED_EXE_CONTAINS: &[&str] = &[
    "uninstall",
    "updater",
    "crash",
    "reporter",
    "helper",
    "elevat",
    "vc_redist",
    "createdump",
    "jabswitch",
    "kinit",
    "klist",
    "ktab",
    "rmiregistry",
    "keytool",
    "jcmd",
    "jdb",
];

fn is_excluded_exe_name(lower_name: &str) -> bool {
    if lower_name.starts_with("unins") || lower_name.starts_with("setup") {
        return true;
    }
    if lower_name.ends_with("update.exe")
        || lower_name.ends_with("setup.exe")
        || lower_name.ends_with("service.exe")
    {
        return true;
    }
    EXCLUDED_EXE_CONTAINS.iter().any(|needle| lower_name.contains(needle))
}

fn app_name_tokens(app_name: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "for", "app", "x64", "x86", "64", "32", "bit", "lts", "sdk", "jre", "jdk",
        "windows", "edition", "desktop", "client", "version",
    ];
    app_name
        .split(|c: char| !c.is_alphanumeric())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 2 && !STOP.contains(&s.as_str()))
        .collect()
}

fn is_java_app_name(app_name: &str) -> bool {
    let lower = app_name.to_ascii_lowercase();
    ["temurin", "adoptium", "jdk", "jre", "java", "corretto", "zulu", "openjdk"]
        .iter()
        .any(|k| lower.contains(k))
}

fn collect_exe_search_dirs(dir: &Path) -> Vec<(PathBuf, bool)> {
    let mut dirs: Vec<(PathBuf, bool)> = vec![(dir.to_path_buf(), true)];
    let Ok(entries) = fs::read_dir(dir) else {
        return dirs;
    };
    let mut priority_subdirs = Vec::new();
    let mut other_subdirs = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_priority = matches!(
            name.as_str(),
            "bin" | "application" | "app" | "current" | "program" | "client" | "launcher"
        ) || name.starts_with("app-");

        if is_priority {
            priority_subdirs.push((path.clone(), false));
        } else {
            other_subdirs.push((path.clone(), false));
        }

        if matches!(name.as_str(), "jre" | "jdk") {
            let nested_bin = path.join("bin");
            if nested_bin.is_dir() {
                priority_subdirs.push((nested_bin, false));
            }
        } else if let Ok(sub_entries) = fs::read_dir(&path) {
            for sub in sub_entries.flatten() {
                let sub_path = sub.path();
                if !sub_path.is_dir() {
                    continue;
                }
                let sub_name = sub.file_name().to_string_lossy().to_ascii_lowercase();
                if matches!(sub_name.as_str(), "application" | "bin") {
                    priority_subdirs.push((sub_path, false));
                }
            }
        }
    }

    dirs.extend(priority_subdirs);
    dirs.extend(other_subdirs);
    dirs.truncate(48);
    dirs
}

/// Searches `dir` (root + prioritized depth-1 subdirs including `bin/`, `Application/`,
/// `jre/bin/`, `jdk/bin/`) for the best primary executable file. Never returns a directory.
pub fn find_primary_exe_in_dir(dir: &Path, app_name: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    let tokens = app_name_tokens(app_name);
    let compact_name: String = app_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let java_app = is_java_app_name(app_name);

    let mut best: Option<(u32, u64, PathBuf)> = None;

    for (search_dir, is_root) in collect_exe_search_dirs(dir) {
        let Ok(entries) = fs::read_dir(&search_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if ext.as_deref() != Some("exe") {
                continue;
            }
            let file_name_lower = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if is_generic_windows_host(&file_name_lower) || is_excluded_exe_name(&file_name_lower) {
                continue;
            }

            let stem_lower = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let compact_stem: String = stem_lower
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();

            let mut score = if is_root { 60u32 } else { 0u32 };
            if !compact_name.is_empty() && compact_stem == compact_name {
                score += 1000;
            } else if !compact_name.is_empty()
                && compact_stem.len() >= 3
                && compact_name.contains(&compact_stem)
            {
                score += 800;
            }
            for tok in &tokens {
                if stem_lower == *tok {
                    score += 1000;
                } else if stem_lower.starts_with(tok) {
                    score += 400;
                } else if stem_lower.contains(tok) {
                    score += 200;
                }
            }
            if java_app {
                if file_name_lower == "javaw.exe" {
                    score += 900;
                } else if file_name_lower == "java.exe" {
                    score += 700;
                }
            }

            let size = path.metadata().map(|m| m.len()).unwrap_or(0);
            let is_better = match &best {
                None => true,
                Some((best_score, best_size, _)) => {
                    score > *best_score || (score == *best_score && size > *best_size)
                }
            };
            if is_better {
                best = Some((score, size, path));
            }
        }
    }

    best.map(|(_, _, path)| path)
}

/// Searches `dir` and common asset subfolders (`resources`, `assets`, `icons`) for a `.ico` file.
pub fn find_ico_in_dir(dir: &Path, app_name: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    let mut search_dirs = vec![dir.to_path_buf()];
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if matches!(name.as_str(), "resources" | "assets" | "icons" | "icon") {
                search_dirs.push(p);
            }
        }
    }

    let tokens = app_name_tokens(app_name);
    let mut best: Option<(u32, u64, PathBuf)> = None;

    for sd in search_dirs {
        let Ok(entries) = fs::read_dir(sd) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if ext.as_deref() != Some("ico") {
                continue;
            }
            let stem_lower = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if stem_lower.starts_with("unins") {
                continue;
            }
            let mut score = 10u32;
            for tok in &tokens {
                if stem_lower == *tok {
                    score += 100;
                } else if stem_lower.contains(tok) {
                    score += 40;
                }
            }
            let size = path.metadata().map(|m| m.len()).unwrap_or(0);
            let is_better = match &best {
                None => true,
                Some((bs, bz, _)) => score > *bs || (score == *bs && size > *bz),
            };
            if is_better {
                best = Some((score, size, path));
            }
        }
    }

    best.map(|(_, _, path)| path)
}

/// Looks for a fallback uninstaller executable in `dir`, `dir/Uninstall`, or `dir/Installer`.
pub fn find_fallback_uninstaller_in_dir(dir: &Path) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    let mut search_dirs = vec![dir.to_path_buf()];
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if matches!(name.as_str(), "uninstall" | "installer") {
                    search_dirs.push(p);
                }
            }
        }
    }

    for sd in search_dirs {
        let Ok(entries) = fs::read_dir(sd) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if ext.as_deref() != Some("exe") {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if name.starts_with("unins") || name.contains("uninstall") {
                return Some(path);
            }
        }
    }

    None
}

fn split_windows_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Rewrites an `MsiExec.exe /I{GUID}` or `/X{GUID}` uninstall string into a clean uninstall invocation.
pub fn rewrite_msi_uninstall(cmd: &str, silent: bool) -> Option<(String, Vec<String>)> {
    let lower = cmd.to_ascii_lowercase();
    if !lower.contains("msiexec") {
        return None;
    }

    let start = cmd.find('{')?;
    let end = cmd[start..].find('}')? + start;
    let guid = &cmd[start..=end];
    if guid.len() < 10 {
        return None;
    }

    let mut args = vec!["/X".to_string(), guid.to_string()];
    if silent {
        args.push("/qn".to_string());
        args.push("/norestart".to_string());
    }
    Some(("msiexec.exe".to_string(), args))
}

/// Validates an Appx package full name so it cannot inject PowerShell commands.
pub fn is_valid_appx_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Parses PowerShell `Get-AppxPackage | ConvertTo-Json` output (single object or array).
pub fn parse_appx_json(raw: &str) -> Vec<AppxRecord> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Vec::new();
    }
    if let Ok(list) = serde_json::from_str::<Vec<AppxRecord>>(trimmed) {
        return list;
    }
    if let Ok(single) = serde_json::from_str::<AppxRecord>(trimmed) {
        return vec![single];
    }
    Vec::new()
}

/// Derives a human-readable publisher name from a reverse-DNS bundle identifier.
pub fn derive_publisher_from_bundle_id(bundle_id: &str) -> String {
    let parts: Vec<&str> = bundle_id.split('.').collect();
    let candidate = if parts.len() >= 2 && !parts[1].is_empty() {
        parts[1]
    } else if !parts.is_empty() {
        parts[0]
    } else {
        return "Unknown".to_string();
    };

    let mut chars = candidate.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => "Unknown".to_string(),
    }
}

/// Parses a macOS `Contents/Info.plist` file (XML or binary format).
pub fn parse_info_plist_bytes(bytes: &[u8], fallback_name: &str) -> Option<MacBundleMeta> {
    let value = plist::Value::from_reader(std::io::Cursor::new(bytes)).ok()?;
    let dict = value.as_dictionary()?;

    let str_key = |key: &str| {
        dict.get(key)
            .and_then(|v| v.as_string())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let name = str_key("CFBundleDisplayName")
        .or_else(|| str_key("CFBundleName"))
        .unwrap_or_else(|| fallback_name.to_string());
    let bundle_id = str_key("CFBundleIdentifier");
    let version = str_key("CFBundleShortVersionString")
        .or_else(|| str_key("CFBundleVersion"))
        .unwrap_or_else(|| "0.0.0".to_string());
    let publisher = bundle_id
        .as_deref()
        .map(derive_publisher_from_bundle_id)
        .unwrap_or_else(|| "Unknown".to_string());
    let icon_file = str_key("CFBundleIconFile").or_else(|| str_key("CFBundleIconName"));

    Some(MacBundleMeta {
        name,
        bundle_id,
        version,
        publisher,
        icon_file,
    })
}

/// Parses the `[Desktop Entry]` section of a Linux `.desktop` file.
pub fn parse_desktop_entry(content: &str, path: &Path) -> Option<DesktopEntryMeta> {
    let mut in_main_section = false;
    let mut fields: HashMap<String, String> = HashMap::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed == "[Desktop Entry]" {
                in_main_section = true;
            } else if in_main_section {
                break;
            }
            continue;
        }
        if !in_main_section {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            fields
                .entry(k.trim().to_string())
                .or_insert_with(|| v.trim().to_string());
        }
    }

    let name = fields.get("Name")?.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let exec = fields.get("Exec").cloned().unwrap_or_default();
    let try_exec = fields.get("TryExec").cloned().filter(|s| !s.is_empty());
    let icon = fields.get("Icon").cloned().filter(|s| !s.is_empty());
    let entry_type = fields
        .get("Type")
        .cloned()
        .unwrap_or_else(|| "Application".to_string());
    let no_display = fields
        .get("NoDisplay")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let hidden = fields
        .get("Hidden")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let categories = fields
        .get("Categories")
        .map(|c| {
            c.split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    Some(DesktopEntryMeta {
        path: path.to_string_lossy().to_string(),
        name,
        exec,
        try_exec,
        icon,
        entry_type,
        no_display,
        hidden,
        categories,
        startup_wm_class: fields.get("StartupWMClass").cloned().filter(|s| !s.is_empty()),
        flatpak_id: fields.get("X-Flatpak").cloned().filter(|s| !s.is_empty()),
        snap_name: fields
            .get("X-SnapInstanceName")
            .cloned()
            .filter(|s| !s.is_empty()),
    })
}

/// Strips desktop entry field codes (`%u`, `%F`, etc.) and `env KEY=VAL` wrappers
/// to extract the executable binary path or name.
pub fn strip_desktop_exec_codes(exec: &str) -> Option<String> {
    let tokens = shlex::split(exec)?;
    let mut iter = tokens.into_iter().peekable();

    while let Some(tok) = iter.next() {
        if tok.starts_with('%') {
            continue;
        }
        if tok == "env" || tok == "/usr/bin/env" {
            // Skip env assignments like KEY=value or flags like -u VAR
            while let Some(next) = iter.peek() {
                if next.contains('=') || next.starts_with('-') {
                    iter.next();
                } else {
                    break;
                }
            }
            continue;
        }
        if !tok.is_empty() {
            return Some(tok);
        }
    }
    None
}

/// Parses `dpkg-query -W -f='${Package}\t${Version}\t${Installed-Size}\t${Maintainer}\t${Status}\t${Priority}\n'`.
pub fn parse_dpkg_query_output(output: &str) -> Vec<DpkgRecord> {
    let mut records = Vec::new();
    for line in output.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 {
            continue;
        }
        let status = cols[4].trim();
        if !status.contains("installed") {
            continue;
        }
        let size_kb: u64 = cols[2].trim().parse().unwrap_or(0);
        records.push(DpkgRecord {
            package: cols[0].trim().to_string(),
            version: cols[1].trim().to_string(),
            size_bytes: size_kb.saturating_mul(1024),
            maintainer: cols[3].trim().to_string(),
            status: status.to_string(),
            priority: cols.get(5).copied().unwrap_or("").trim().to_string(),
        });
    }
    records
}

/// Parses `dpkg -S <files...>` batch output into a map from absolute path to owning package.
pub fn parse_dpkg_owner_batch(output: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in output.lines() {
        if let Some((pkg, path)) = line.split_once(':') {
            let pkg_clean = pkg.trim().to_string();
            let path_clean = path.trim().to_string();
            if !pkg_clean.is_empty() && !path_clean.is_empty() {
                map.entry(path_clean).or_insert(pkg_clean);
            }
        }
    }
    map
}

/// Parses `flatpak list --app --columns=name,application,version,origin,size`.
pub fn parse_flatpak_list_output(output: &str) -> Vec<FlatpakRecord> {
    let mut records = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 2 {
            continue;
        }
        let size_bytes = cols.get(4).map(|s| parse_human_size(s)).unwrap_or(0);
        records.push(FlatpakRecord {
            name: cols[0].trim().to_string(),
            app_id: cols[1].trim().to_string(),
            version: cols.get(2).copied().unwrap_or("").trim().to_string(),
            origin: cols.get(3).copied().unwrap_or("flathub").trim().to_string(),
            size_bytes,
        });
    }
    records
}

/// Parses a human-readable size string like `"420.5 MB"` or `"1.2 GiB"`.
pub fn parse_human_size(raw: &str) -> u64 {
    let cleaned = raw.trim().replace('\u{00a0}', " ");
    let mut parts = cleaned.split_whitespace();
    let Some(num_str) = parts.next() else {
        return 0;
    };
    let num: f64 = num_str.replace(',', ".").parse().unwrap_or(0.0);
    let unit = parts.next().unwrap_or("B").to_ascii_lowercase();
    let mult: f64 = match unit.as_str() {
        "kb" | "kib" | "k" => 1024.0,
        "mb" | "mib" | "m" => 1024.0 * 1024.0,
        "gb" | "gib" | "g" => 1024.0 * 1024.0 * 1024.0,
        "tb" | "tib" | "t" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (num * mult).max(0.0) as u64
}

/// Parses `snap list` output (skipping header line).
pub fn parse_snap_list_output(output: &str) -> Vec<SnapRecord> {
    let mut records = Vec::new();
    for (idx, line) in output.lines().enumerate() {
        if idx == 0 && line.to_ascii_lowercase().starts_with("name ") {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 5 {
            continue;
        }
        records.push(SnapRecord {
            name: cols[0].to_string(),
            version: cols[1].to_string(),
            publisher: cols[4].to_string(),
            notes: cols.get(5).copied().unwrap_or("").to_string(),
        });
    }
    records
}

fn alnum_lower(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn norm_dir_for_cmp(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/").to_ascii_lowercase();
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

/// Returns true when the scanned application entry refers to Aether Uninstaller itself.
pub fn is_self_app(
    name: &str,
    bundle_or_package_id: Option<&str>,
    install_location: Option<&str>,
    registry_key: Option<&str>,
    current_exe_dir: Option<&Path>,
) -> bool {
    let name_norm = alnum_lower(name);
    if matches!(name_norm.as_str(), "aetheruninstaller" | "aetheruninstalltool") {
        return true;
    }

    if let Some(pkg) = bundle_or_package_id {
        let pkg_norm = alnum_lower(pkg);
        if matches!(
            pkg_norm.as_str(),
            "comhankyleisplayaetheruninstalltool" | "aetheruninstaller" | "aetheruninstalltool"
        ) {
            return true;
        }
    }

    if let Some(reg) = registry_key {
        if let Some(last) = reg.trim_end_matches('\\').rsplit('\\').next() {
            let last_norm = alnum_lower(last);
            if matches!(last_norm.as_str(), "aetheruninstaller" | "aetheruninstalltool") {
                return true;
            }
        }
    }

    if let (Some(loc), Some(exe_dir)) = (install_location, current_exe_dir) {
        let loc_norm = norm_dir_for_cmp(loc);
        let exe_norm = norm_dir_for_cmp(&exe_dir.to_string_lossy());
        if !loc_norm.is_empty()
            && !exe_norm.is_empty()
            && (exe_norm == loc_norm || exe_norm.starts_with(&format!("{loc_norm}/")))
        {
            return true;
        }
    }

    false
}

/// Converts a standard MSI GUID (`{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`) into the
/// 32-character packed uppercase hex ProductCode used under `Installer\Products\<packed>`.
pub fn msi_guid_to_packed_product_code(guid: &str) -> Option<String> {
    let cleaned = guid.trim().trim_start_matches('{').trim_end_matches('}');
    let segments: Vec<&str> = cleaned.split('-').collect();
    if segments.len() != 5 {
        return None;
    }
    let expected = [8usize, 4, 4, 4, 12];
    for (seg, len) in segments.iter().zip(expected.iter()) {
        if seg.len() != *len || !seg.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
    }

    let mut out = String::with_capacity(32);
    for seg in &segments[..3] {
        for ch in seg.chars().rev() {
            out.push(ch.to_ascii_uppercase());
        }
    }
    for seg in &segments[3..] {
        let bytes = seg.as_bytes();
        for pair in bytes.as_chunks::<2>().0 {
            out.push((pair[1] as char).to_ascii_uppercase());
            out.push((pair[0] as char).to_ascii_uppercase());
        }
    }
    Some(out)
}

/// Matches an application display name against `(exe_stem_lower, resolved_exe_path)` pairs
/// collected from Windows `App Paths` registry keys.
pub fn match_app_path_exe<'a>(app_name: &str, app_paths: &'a [(String, String)]) -> Option<&'a str> {
    const VENDOR_ONLY: &[&str] = &["microsoft", "google", "adobe", "apple", "mozilla", "oracle"];

    let compact_name: String = app_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let tokens = app_name_tokens(app_name);
    let non_vendor_tokens: Vec<&String> = tokens
        .iter()
        .filter(|t| !VENDOR_ONLY.contains(&t.as_str()))
        .collect();
    let match_tokens: Vec<&str> = if non_vendor_tokens.is_empty() {
        tokens.iter().map(|s| s.as_str()).collect()
    } else {
        non_vendor_tokens.into_iter().map(|s| s.as_str()).collect()
    };

    let mut best: Option<(u32, &'a str)> = None;
    for (stem_raw, path) in app_paths {
        let stem = stem_raw.trim().to_ascii_lowercase();
        let exe_name = format!("{stem}.exe");
        if stem.is_empty() || is_generic_windows_host(&exe_name) || is_excluded_exe_name(&exe_name)
        {
            continue;
        }

        let mut score = 0u32;
        if !compact_name.is_empty() && stem == compact_name {
            score = 1000;
        } else {
            for tok in &match_tokens {
                if tok.len() >= 3 && stem == *tok {
                    let candidate = if stem.len() >= 4 { 1000 } else { 900 };
                    score = score.max(candidate);
                }
            }
        }
        if score < 900 {
            continue;
        }

        let better = match best {
            None => true,
            Some((best_score, _)) => score > best_score,
        };
        if better {
            best = Some((score, path.as_str()));
        }
    }

    best.map(|(_, path)| path)
}

/// Checks targeted standard Windows install directories when an MSI entry omits `InstallLocation`
/// (e.g., Google Chrome Enterprise MSI). Never performs a full-disk walk and never returns a dir.
pub fn find_exe_in_standard_windows_dirs(
    app_name: &str,
    publisher: &str,
    roots: &[PathBuf],
) -> Option<PathBuf> {
    let lower_name = app_name.to_ascii_lowercase();
    let mut chrome_rels: Vec<&str> = Vec::new();
    if lower_name.contains("chrome") {
        if lower_name.contains("canary") || lower_name.contains("sxs") {
            chrome_rels.push("Google/Chrome SxS/Application/chrome.exe");
        } else if lower_name.contains("beta") {
            chrome_rels.push("Google/Chrome Beta/Application/chrome.exe");
        } else if lower_name.contains("dev") {
            chrome_rels.push("Google/Chrome Dev/Application/chrome.exe");
        }
        chrome_rels.push("Google/Chrome/Application/chrome.exe");
    }

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for rel in &chrome_rels {
            let candidate = join_relative_segments(root, rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let trimmed_name = app_name.trim();
    if trimmed_name.is_empty() {
        return None;
    }
    let pub_first = publisher
        .split(|c: char| !c.is_alphanumeric())
        .find(|s| s.len() >= 2)
        .unwrap_or("");
    let name_words: Vec<&str> = trimmed_name.split_whitespace().collect();
    let tokens = app_name_tokens(trimmed_name);

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut candidate_dirs: Vec<PathBuf> = vec![root.join(trimmed_name)];
        if !pub_first.is_empty() && name_words.len() >= 2 {
            let remainder = if name_words[0].eq_ignore_ascii_case(pub_first) {
                name_words[1..].join(" ")
            } else {
                trimmed_name.to_string()
            };
            let vendor_prod = root.join(pub_first).join(&remainder);
            candidate_dirs.push(vendor_prod.join("Application"));
            candidate_dirs.push(vendor_prod);
        }
        if tokens.len() >= 2 {
            let tok_dir = root.join(&tokens[0]).join(&tokens[1]);
            candidate_dirs.push(tok_dir.join("Application"));
            candidate_dirs.push(tok_dir);
        }
        for dir in candidate_dirs {
            if let Some(exe) = find_primary_exe_in_dir(&dir, trimmed_name) {
                return Some(exe);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_paths_and_icon_strings() {
        assert_eq!(
            normalize_windows_path(r#" "C:\Users\HANSON\AppData\Local\LocModel" "#),
            r"C:\Users\HANSON\AppData\Local\LocModel"
        );
        assert_eq!(
            expand_all_env_vars_with(r"%localappdata%\Programs\App", |k| {
                if k.eq_ignore_ascii_case("LOCALAPPDATA") {
                    Some(r"C:\Users\Alice\AppData\Local".to_string())
                } else {
                    None
                }
            }),
            r"C:\Users\Alice\AppData\Local\Programs\App"
        );
        assert_eq!(
            parse_windows_icon_path(r#""C:\Program Files\App\app.exe",0"#).as_deref(),
            Some(r"C:\Program Files\App\app.exe")
        );
        assert_eq!(
            parse_windows_icon_path(r#"C:\App\icon.ico,-101"#).as_deref(),
            Some(r"C:\App\icon.ico")
        );
        assert_eq!(
            parse_windows_icon_path(r#""C:\App\app.exe,0""#).as_deref(),
            Some(r"C:\App\app.exe")
        );
        assert!(is_generic_windows_host(r"C:\Windows\System32\msiexec.exe"));
        assert!(!is_generic_windows_host(r"C:\Apps\LocModel\LocModel.exe"));
    }

    #[test]
    fn parses_windows_msi_and_dates() {
        let (prog, args) = rewrite_msi_uninstall(
            "MsiExec.exe /I{12345678-1234-1234-1234-1234567890AB}",
            true,
        )
        .unwrap();
        assert_eq!(prog, "msiexec.exe");
        assert_eq!(
            args,
            vec!["/X", "{12345678-1234-1234-1234-1234567890AB}", "/qn", "/norestart"]
        );

        let (p2, a2) =
            parse_uninstall_command(r#""C:\Program Files\Acme App\uninstall.exe" /S /ALLUSERS"#)
                .unwrap();
        assert_eq!(p2, r"C:\Program Files\Acme App\uninstall.exe");
        assert_eq!(a2, vec!["/S", "/ALLUSERS"]);

        assert_eq!(
            parse_windows_install_date("20261219").as_deref(),
            Some("2026-12-19")
        );
        assert_eq!(parse_windows_install_date("20261399"), None);
        assert!(is_valid_appx_package_name(
            "Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe"
        ));
        assert!(!is_valid_appx_package_name("bad; Remove-Item C:\\"));
    }

    #[test]
    fn parses_appx_single_array_and_null_fields() {
        let single = r#"{"Name":"Foo","PackageFullName":"Foo_1.0_x64__abc","Version":"1.0","Publisher":"CN=Foo","InstallLocation":"C:\\Apps\\Foo","IsFramework":false}"#;
        assert_eq!(parse_appx_json(single).len(), 1);
        let arr = format!("[{single}]");
        assert_eq!(parse_appx_json(&arr)[0].name, "Foo");

        let with_nulls = r#"[{"Name":"NullApp","PackageFullName":"NullApp_1.0__xyz","Version":null,"Publisher":null,"PublisherId":null,"InstallLocation":null,"IsFramework":null}]"#;
        let parsed = parse_appx_json(with_nulls);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "NullApp");
        assert_eq!(parsed[0].install_location, "");
        assert!(!parsed[0].is_framework);
    }

    #[test]
    fn parses_macos_info_plist_with_icon() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key><string>Nova Studio</string>
  <key>CFBundleIdentifier</key><string>com.novacorp.studio</string>
  <key>CFBundleShortVersionString</key><string>2.4.1</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
</dict>
</plist>"#;
        let meta = parse_info_plist_bytes(xml.as_bytes(), "Fallback").unwrap();
        assert_eq!(meta.name, "Nova Studio");
        assert_eq!(meta.bundle_id.as_deref(), Some("com.novacorp.studio"));
        assert_eq!(meta.version, "2.4.1");
        assert_eq!(meta.publisher, "Novacorp");
        assert_eq!(meta.icon_file.as_deref(), Some("AppIcon"));
    }

    #[test]
    fn parses_linux_desktop_dpkg_flatpak_and_snap() {
        let desktop = r#"[Desktop Entry]
Type=Application
Name=Obsidian Notes
Exec=env GDK_BACKEND=wayland /opt/obsidian/obsidian %U
TryExec=/opt/obsidian/obsidian
Icon=obsidian
Categories=Office;Utility;
NoDisplay=false

[Desktop Action NewWindow]
Name=New Window
Exec=/opt/wrong-action/bin
"#;
        let entry = parse_desktop_entry(
            desktop,
            Path::new("/usr/share/applications/obsidian.desktop"),
        )
        .unwrap();
        assert_eq!(entry.name, "Obsidian Notes");
        assert_eq!(entry.icon.as_deref(), Some("obsidian"));
        assert_eq!(
            strip_desktop_exec_codes(&entry.exec).as_deref(),
            Some("/opt/obsidian/obsidian")
        );

        let batch = parse_dpkg_owner_batch(
            "code: /usr/share/applications/code.desktop\nfirefox: /usr/share/applications/firefox.desktop\n",
        );
        assert_eq!(
            batch.get("/usr/share/applications/code.desktop").map(String::as_str),
            Some("code")
        );

        let dpkg = "firefox\t134.0\t245760\tMozilla <team@mozilla.org>\tinstall ok installed\toptional\nremoved-pkg\t1.0\t10\tBob\tdeinstall ok config-files\toptional\n";
        let pkgs = parse_dpkg_query_output(dpkg);
        assert_eq!(pkgs.len(), 1);
        assert_eq!(pkgs[0].package, "firefox");
        assert_eq!(pkgs[0].size_bytes, 245760 * 1024);

        let flatpak = "Blender\torg.blender.Blender\t4.3.0\tflathub\t1.5 GB\n";
        let fps = parse_flatpak_list_output(flatpak);
        assert_eq!(fps.len(), 1);
        assert_eq!(fps[0].app_id, "org.blender.Blender");
        assert!(fps[0].size_bytes > 1_000_000_000);

        let snap = "Name     Version  Rev  Tracking       Publisher   Notes\ncode     1.96.0   178  latest/stable  vscode**    classic\n";
        let snaps = parse_snap_list_output(snap);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].name, "code");
        assert_eq!(snaps[0].notes, "classic");
    }

    #[test]
    fn detects_guids_and_cleans_x509_publishers() {
        assert!(is_guid_like("1527c705-839a-4832-9118-54d4Bd6a0c89"));
        assert!(is_guid_like("{44E83376-CE68-45EB-9B3C-1234567890AB}"));
        assert!(!is_guid_like("Google Chrome"));
        assert!(!is_guid_like("1527c705-839a-4832-9118-54d4bd6a0c8g"));

        assert_eq!(
            clean_x509_publisher("CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, C=US"),
            "Microsoft Corporation"
        );
        assert_eq!(
            clean_x509_publisher("CN=1527c705-839a-4832-9118-54d4bd6a0c89, O=Contoso Ltd, C=US"),
            "Contoso Ltd"
        );
        assert_eq!(
            clean_x509_publisher(r#"CN="Acme, Inc.", O=Acme"#),
            "Acme, Inc."
        );
        assert_eq!(clean_x509_publisher("Spotify AB"), "Spotify AB");
    }

    #[test]
    fn parses_appx_manifest_and_resolves_mrt_logo() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<Package>
  <Properties>
    <DisplayName>ms-resource:AppDisplayName</DisplayName>
    <PublisherDisplayName>Microsoft Corporation</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Applications>
    <Application Id="App">
      <uap:VisualElements
        DisplayName="Windows Terminal"
        Square44x44Logo="Assets\Square44x44Logo.png"
        Square150x150Logo="Assets\Square150x150Logo.png" />
    </Application>
  </Applications>
</Package>"#;
        let meta = parse_appx_manifest_xml(xml);
        assert_eq!(meta.display_name.as_deref(), Some("Windows Terminal"));
        assert_eq!(
            meta.publisher_display_name.as_deref(),
            Some("Microsoft Corporation")
        );
        assert!(!meta.app_list_entry_none);
        assert_eq!(meta.logo_paths[0], r"Assets\Square44x44Logo.png");

        let dir = tempfile::TempDir::new().unwrap();
        let assets = dir.path().join("Assets");
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("Square44x44Logo.contrast-white.png"), vec![1u8; 500]).unwrap();
        fs::write(assets.join("Square44x44Logo.scale-100.png"), vec![1u8; 100]).unwrap();
        fs::write(assets.join("Square44x44Logo.scale-200.png"), vec![1u8; 200]).unwrap();
        let unplated = assets.join("Square44x44Logo.targetsize-48_altform-unplated.png");
        fs::write(&unplated, vec![1u8; 150]).unwrap();

        let resolved = resolve_appx_logo_file(dir.path(), &meta.logo_paths).unwrap();
        assert_eq!(resolved, unplated);
    }

    #[test]
    fn classifies_system_appx_packages() {
        let base_rec = |name: &str, loc: &str, sig: &str, fw: bool, nr: bool, res: bool| {
            AppxRecord {
                name: name.to_string(),
                package_full_name: format!("{name}_1.0.0.0_x64__abc"),
                package_family_name: format!("{name}_abc"),
                publisher_id: "abc".to_string(),
                publisher: "CN=Test".to_string(),
                version: "1.0.0.0".to_string(),
                install_location: loc.to_string(),
                is_framework: fw,
                non_removable: nr,
                signature_kind: sig.to_string(),
                is_resource_package: res,
                start_app_name: String::new(),
            }
        };

        assert!(is_system_appx(
            &base_rec(
                "1527c705-839a-4832-9118-54d4Bd6a0c89",
                r"C:\Windows\SystemApps\FilePicker",
                "System",
                false,
                true,
                false
            ),
            None,
            Some("1527c705-839a-4832-9118-54d4Bd6a0c89")
        ));
        assert!(is_system_appx(
            &base_rec("Microsoft.UI.Xaml.2.8", r"C:\Program Files\WindowsApps\UI", "Store", true, false, false),
            None,
            Some("UI Xaml")
        ));
        assert!(is_system_appx(
            &base_rec("Some.Pkg", r"C:\Program Files\WindowsApps\Some.Pkg", "Store", false, false, false),
            None,
            None
        ));
        assert!(is_system_appx(
            &base_rec("Hidden.Pkg", r"C:\Program Files\WindowsApps\Hidden.Pkg", "Store", false, false, false),
            Some(&AppxManifestMeta {
                app_list_entry_none: true,
                ..Default::default()
            }),
            Some("Hidden App")
        ));
        assert!(is_windows_system_install_dir(r"C:\Windows\SystemApps\Microsoft.LockApp"));
        assert!(!is_windows_system_install_dir(r"C:\Program Files\WindowsApps\Spotify"));

        assert!(!is_system_appx(
            &base_rec("SpotifyAB.SpotifyMusic", r"C:\Program Files\WindowsApps\Spotify", "Store", false, false, false),
            None,
            Some("Spotify")
        ));
    }

    #[test]
    fn finds_primary_exe_and_parses_windows_uninstall_variants() {
        // Eclipse Temurin layout: bin/javaw.exe + helper CLI tools
        let temurin = tempfile::TempDir::new().unwrap();
        let bin = temurin.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("keytool.exe"), vec![0u8; 4096]).unwrap();
        fs::write(bin.join("java.exe"), vec![0u8; 2048]).unwrap();
        let javaw = bin.join("javaw.exe");
        fs::write(&javaw, vec![0u8; 2048]).unwrap();
        assert_eq!(
            find_primary_exe_in_dir(temurin.path(), "Eclipse Temurin JDK 21 (x64)").unwrap(),
            javaw
        );

        // Google Chrome layout: excludes uninstaller/updater
        let chrome_dir = tempfile::TempDir::new().unwrap();
        fs::write(chrome_dir.path().join("unins000.exe"), vec![0u8; 5000]).unwrap();
        let chrome = chrome_dir.path().join("chrome.exe");
        fs::write(&chrome, vec![0u8; 1024]).unwrap();
        assert_eq!(
            find_primary_exe_in_dir(chrome_dir.path(), "Google Chrome").unwrap(),
            chrome
        );

        // Mirror Program Files swap
        assert_eq!(
            mirror_program_files_path(r"C:\Program Files (x86)\Google\Chrome\chrome.exe").as_deref(),
            Some(r"C:\Program Files\Google\Chrome\chrome.exe")
        );
        assert_eq!(
            mirror_program_files_path(r"C:\Program Files\Acme\app.exe").as_deref(),
            Some(r"C:\Program Files (x86)\Acme\app.exe")
        );

        // Dynamic multi-occurrence env expansion
        assert_eq!(
            expand_all_env_vars_with(r"%CUSTOM%\a\%CUSTOM%\b", |k| {
                if k == "CUSTOM" {
                    Some("X".to_string())
                } else {
                    None
                }
            }),
            r"X\a\X\b"
        );

        // Quoted command with args inside quotes + .bat/.cmd unquoted
        let (p_quoted, a_quoted) =
            parse_uninstall_command(r#""C:\Program Files\Acme\unins.exe /S""#).unwrap();
        assert_eq!(p_quoted, r"C:\Program Files\Acme\unins.exe");
        assert_eq!(a_quoted, vec!["/S"]);

        let (p_bat, a_bat) =
            parse_uninstall_command(r"C:\My Tools\Acme App\uninstall.bat /quiet").unwrap();
        assert_eq!(p_bat, r"C:\My Tools\Acme App\uninstall.bat");
        assert_eq!(a_bat, vec!["/quiet"]);

        // Relative uninstaller resolution against install_location
        let rel_dir = tempfile::TempDir::new().unwrap();
        let uninst = rel_dir.path().join("Uninstall");
        fs::create_dir_all(&uninst).unwrap();
        let uninst_exe = uninst.join("remove.exe");
        fs::write(&uninst_exe, b"exe").unwrap();
        let resolved = resolve_windows_uninstaller_path(
            r"Uninstall\remove.exe",
            Some(&rel_dir.path().to_string_lossy()),
        );
        assert_eq!(PathBuf::from(resolved), uninst_exe);
    }

    #[test]
    fn identifies_self_app_and_keeps_other_apps() {
        let exe_dir = Path::new("/opt/Aether Uninstaller");
        assert!(is_self_app("Aether Uninstaller", None, None, None, Some(exe_dir)));
        assert!(is_self_app("AetherUninstallTool", None, None, None, None));
        assert!(is_self_app(
            "Uninstaller Utility",
            Some("com.hankyleisplay.aetheruninstalltool"),
            None,
            None,
            None
        ));
        assert!(is_self_app(
            "Some App",
            Some("aether-uninstaller"),
            None,
            None,
            None
        ));
        assert!(is_self_app(
            "Custom Label",
            None,
            None,
            Some(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Aether Uninstaller"),
            None
        ));
        assert!(is_self_app(
            "Custom Label",
            None,
            Some("/opt/Aether Uninstaller"),
            None,
            Some(exe_dir)
        ));
        assert!(is_self_app(
            "Custom Bundle",
            None,
            Some("/Applications/Aether Uninstaller.app"),
            None,
            Some(Path::new("/Applications/Aether Uninstaller.app/Contents/MacOS"))
        ));

        // Unrelated and demo apps MUST NOT be excluded as self
        assert!(!is_self_app("Aether Test Demo", Some("AetherTestDemo"), None, None, Some(exe_dir)));
        assert!(!is_self_app("Aether Broken Path Demo", Some("AetherBrokenDemo"), None, None, Some(exe_dir)));
        assert!(!is_self_app("Google Chrome", Some("com.google.Chrome"), Some("/opt/google/chrome"), None, Some(exe_dir)));
    }

    #[test]
    fn converts_msi_guid_to_packed_product_code() {
        assert_eq!(
            msi_guid_to_packed_product_code("{12345678-9ABC-DEF0-1234-56789ABCDEF0}"),
            Some("87654321CBA90FED21436587A9CBED0F".to_string())
        );
        assert_eq!(
            msi_guid_to_packed_product_code("12345678-9abc-def0-1234-56789abcdef0"),
            Some("87654321CBA90FED21436587A9CBED0F".to_string())
        );
        assert_eq!(msi_guid_to_packed_product_code("not-a-guid"), None);
        assert_eq!(
            msi_guid_to_packed_product_code("{12345678-9ABC-DEF0-1234-56789ABCDEZZ}"),
            None
        );
    }

    #[test]
    fn finds_primary_exe_in_nested_application_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let google_dir = dir.path().join("Google");
        let chrome_dir = google_dir.join("Chrome");
        let app_dir = chrome_dir.join("Application");
        fs::create_dir_all(&app_dir).unwrap();
        let chrome_exe = app_dir.join("chrome.exe");
        fs::write(&chrome_exe, b"MZfake").unwrap();

        assert_eq!(
            find_primary_exe_in_dir(&google_dir, "Google Chrome"),
            Some(chrome_exe.clone())
        );
        assert_eq!(
            find_primary_exe_in_dir(&chrome_dir, "Google Chrome"),
            Some(chrome_exe)
        );
    }

    #[test]
    fn matches_app_path_exe_and_rejects_vendor_only_or_excluded() {
        let app_paths = vec![
            (
                "chrome".to_string(),
                r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
            ),
            (
                "google".to_string(),
                r"C:\Program Files\Google\Updater\google.exe".to_string(),
            ),
            (
                "msiexec".to_string(),
                r"C:\Windows\System32\msiexec.exe".to_string(),
            ),
            (
                "uninstall".to_string(),
                r"C:\Program Files\Foo\uninstall.exe".to_string(),
            ),
        ];

        assert_eq!(
            match_app_path_exe("Google Chrome", &app_paths),
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
        );
        assert_eq!(match_app_path_exe("Google Update Helper", &app_paths), None);
        assert_eq!(match_app_path_exe("msiexec tool", &app_paths), None);
        assert_eq!(match_app_path_exe("Uninstall", &app_paths), None);
    }

    #[test]
    fn finds_chrome_exe_in_standard_windows_dirs_without_install_location() {
        let root = tempfile::TempDir::new().unwrap();
        let chrome_exe = root
            .path()
            .join("Google")
            .join("Chrome")
            .join("Application")
            .join("chrome.exe");
        fs::create_dir_all(chrome_exe.parent().unwrap()).unwrap();
        fs::write(&chrome_exe, b"MZfake").unwrap();

        let beta_exe = root
            .path()
            .join("Google")
            .join("Chrome Beta")
            .join("Application")
            .join("chrome.exe");
        fs::create_dir_all(beta_exe.parent().unwrap()).unwrap();
        fs::write(&beta_exe, b"MZfake").unwrap();

        let roots = vec![root.path().to_path_buf()];
        assert_eq!(
            find_exe_in_standard_windows_dirs("Google Chrome", "Google LLC", &roots),
            Some(chrome_exe)
        );
        assert_eq!(
            find_exe_in_standard_windows_dirs("Google Chrome Beta", "Google LLC", &roots),
            Some(beta_exe)
        );
    }
}
