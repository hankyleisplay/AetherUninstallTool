use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

/// Parsed metadata from a macOS `.app/Contents/Info.plist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacBundleMeta {
    pub name: String,
    pub bundle_id: Option<String>,
    pub version: String,
    pub publisher: String,
}

/// Parsed metadata from a Linux `.desktop` entry file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntryMeta {
    pub path: String,
    pub name: String,
    pub exec: String,
    pub try_exec: Option<String>,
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

/// Parsed record from Windows `Get-AppxPackage`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppxRecord {
    pub name: String,
    pub package_full_name: String,
    #[serde(default)]
    pub publisher_id: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub install_location: String,
    #[serde(default)]
    pub is_framework: bool,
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

/// Parses a Windows uninstall command string into `(program, args)`.
/// Handles quoted paths like `"C:\Program Files\App\unins000.exe" /SILENT`.
pub fn parse_uninstall_command(cmd: &str) -> Option<(String, Vec<String>)> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('"') {
        let end_quote = rest.find('"')?;
        let program = rest[..end_quote].to_string();
        let tail = rest[end_quote + 1..].trim();
        let args = split_windows_args(tail);
        return Some((program, args));
    }

    // If unquoted and ends with .exe before spaces (common legacy Windows entries)
    let lower = trimmed.to_ascii_lowercase();
    if let Some(exe_idx) = lower.find(".exe") {
        let split_at = exe_idx + 4;
        if split_at == trimmed.len() || trimmed.as_bytes()[split_at].is_ascii_whitespace() {
            let program = trimmed[..split_at].to_string();
            let tail = trimmed[split_at..].trim();
            return Some((program, split_windows_args(tail)));
        }
    }

    let parts = split_windows_args(trimmed);
    if parts.is_empty() {
        return None;
    }
    let program = parts[0].clone();
    let args = parts[1..].to_vec();
    Some((program, args))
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
    let trimmed = raw.trim();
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

    Some(MacBundleMeta {
        name,
        bundle_id,
        version,
        publisher,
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
            fields.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }

    let name = fields.get("Name")?.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let exec = fields.get("Exec").cloned().unwrap_or_default();
    let try_exec = fields.get("TryExec").cloned().filter(|s| !s.is_empty());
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
        let size_bytes = cols
            .get(4)
            .map(|s| parse_human_size(s))
            .unwrap_or(0);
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(is_valid_appx_package_name("Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe"));
        assert!(!is_valid_appx_package_name("bad; Remove-Item C:\\"));
    }

    #[test]
    fn parses_appx_single_and_array_json() {
        let single = r#"{"Name":"Foo","PackageFullName":"Foo_1.0_x64__abc","Version":"1.0","Publisher":"CN=Foo","InstallLocation":"C:\\Apps\\Foo","IsFramework":false}"#;
        assert_eq!(parse_appx_json(single).len(), 1);
        let arr = format!("[{single}]");
        assert_eq!(parse_appx_json(&arr)[0].name, "Foo");
    }

    #[test]
    fn parses_macos_info_plist() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key><string>Nova Studio</string>
  <key>CFBundleIdentifier</key><string>com.novacorp.studio</string>
  <key>CFBundleShortVersionString</key><string>2.4.1</string>
</dict>
</plist>"#;
        let meta = parse_info_plist_bytes(xml.as_bytes(), "Fallback").unwrap();
        assert_eq!(meta.name, "Nova Studio");
        assert_eq!(meta.bundle_id.as_deref(), Some("com.novacorp.studio"));
        assert_eq!(meta.version, "2.4.1");
        assert_eq!(meta.publisher, "Novacorp");
    }

    #[test]
    fn parses_linux_desktop_dpkg_flatpak_and_snap() {
        let desktop = r#"[Desktop Entry]
Type=Application
Name=Obsidian Notes
Exec=env GDK_BACKEND=wayland /opt/obsidian/obsidian %U
TryExec=/opt/obsidian/obsidian
Categories=Office;Utility;
NoDisplay=false

[Desktop Action NewWindow]
Name=New Window
Exec=/opt/wrong-action/bin
"#;
        let entry = parse_desktop_entry(desktop, Path::new("/usr/share/applications/obsidian.desktop")).unwrap();
        assert_eq!(entry.name, "Obsidian Notes");
        assert_eq!(
            strip_desktop_exec_codes(&entry.exec).as_deref(),
            Some("/opt/obsidian/obsidian")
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
}
