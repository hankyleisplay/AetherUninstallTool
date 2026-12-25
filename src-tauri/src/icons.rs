use std::fs;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;

use crate::models::IconRequest;

const MAX_PNG_BYTES: u64 = 512 * 1024;
const MAX_SVG_BYTES: u64 = 256 * 1024;
const MAX_ICO_BYTES: u64 = 256 * 1024;

/// Detects raw ICO or PNG payloads by magic bytes even when the file has no extension
/// (for example Windows Installer cached `ARPPRODUCTICON` files).
pub fn encode_image_bytes_by_magic(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    let len = meta.len();
    if !(4..=MAX_PNG_BYTES).contains(&len) {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let (mime, max_bytes) = if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        ("image/x-icon", MAX_ICO_BYTES)
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        ("image/png", MAX_PNG_BYTES)
    } else {
        return None;
    };
    if len > max_bytes {
        return None;
    }
    Some(format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes)))
}

/// Encodes a local PNG, SVG, or ICO file (or extensionless ICO/PNG by magic bytes) as a `data:` URL.
pub fn encode_image_file_as_data_url(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let (mime, max_bytes) = match ext.as_str() {
        "png" => ("image/png", MAX_PNG_BYTES),
        "svg" => ("image/svg+xml", MAX_SVG_BYTES),
        "ico" => ("image/x-icon", MAX_ICO_BYTES),
        _ => return encode_image_bytes_by_magic(path),
    };
    let meta = fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > max_bytes {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes)))
}

/// Extracts a native application icon and returns it as a base64 `data:` URL.
pub fn extract_icon_data_url(req: &IconRequest) -> Option<String> {
    // 1. Direct PNG / SVG / ICO file fast-path on all platforms
    if let Some(src) = req.icon_source.as_deref() {
        let p = Path::new(src);
        if let Some(url) = encode_image_file_as_data_url(p) {
            return Some(url);
        }
    }

    // 2. Platform-native extraction
    #[cfg(target_os = "windows")]
    {
        return extract_windows_icon(req);
    }
    #[cfg(target_os = "macos")]
    {
        return extract_macos_icon(req);
    }
    #[cfg(target_os = "linux")]
    {
        extract_linux_icon(req)
    }
}

#[cfg(target_os = "windows")]
fn is_pe_header(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).is_ok() && magic == *b"MZ"
}

#[cfg(target_os = "windows")]
fn extract_windows_file_icon(path: &Path) -> Option<String> {
    use windows_icons::{get_icon_base64_by_path, get_icon_base64_by_path_with_size, IconSize};

    // CRITICAL: Never pass a directory to Windows shell icon APIs — it yields the Explorer folder icon.
    if !path.is_file() {
        return None;
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if matches!(ext.as_str(), "png" | "svg") {
        return encode_image_file_as_data_url(path);
    }

    let path_lower = path.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let is_installer_icon = path_lower.contains("\\windows\\installer\\");
    if matches!(ext.as_str(), "exe" | "dll" | "ico") || is_installer_icon || is_pe_header(path) {
        if let Some(url) = encode_image_bytes_by_magic(path) {
            return Some(url);
        }
        for size in [IconSize::Large, IconSize::Medium] {
            if let Ok(b64) = get_icon_base64_by_path_with_size(path, size) {
                if !b64.is_empty() {
                    return Some(format!("data:image/png;base64,{b64}"));
                }
            }
        }
        if let Ok(b64) = get_icon_base64_by_path(path) {
            if !b64.is_empty() {
                return Some(format!("data:image/png;base64,{b64}"));
            }
        }
        if ext == "ico" {
            return encode_image_file_as_data_url(path);
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn extract_windows_icon(req: &IconRequest) -> Option<String> {
    use crate::models::AppSource;
    use crate::scanner::parsers::{
        find_exe_in_standard_windows_dirs, find_ico_in_dir, find_primary_exe_in_dir,
        is_generic_windows_host, mirror_program_files_path, normalize_windows_path,
        parse_appx_manifest_xml, parse_uninstall_command, parse_windows_icon_path,
        resolve_appx_logo_file, resolve_windows_uninstaller_path,
    };

    let app_name = req.name.as_deref().unwrap_or("");

    let try_dir = |dir: &Path| -> Option<String> {
        if !dir.is_dir() {
            return None;
        }
        find_primary_exe_in_dir(dir, app_name)
            .and_then(|exe| extract_windows_file_icon(&exe))
            .or_else(|| {
                find_ico_in_dir(dir, app_name).and_then(|ico| extract_windows_file_icon(&ico))
            })
    };

    // Store / Appx apps: ONLY read manifest logo PNG assets; never pass package dir to shell APIs.
    if req.source == Some(AppSource::Appx) {
        if let Some(url) = req
            .icon_source
            .as_deref()
            .map(normalize_windows_path)
            .and_then(|cleaned| extract_windows_file_icon(Path::new(&cleaned)))
        {
            return Some(url);
        }
        return req
            .install_location
            .as_deref()
            .map(normalize_windows_path)
            .and_then(|loc| {
                let dir = Path::new(&loc);
                let xml = fs::read_to_string(dir.join("AppxManifest.xml")).ok()?;
                let meta = parse_appx_manifest_xml(&xml);
                let logo_file = resolve_appx_logo_file(dir, &meta.logo_paths)?;
                extract_windows_file_icon(&logo_file)
            });
    }

    // 1. Explicit icon_source file (DisplayIcon / pre-resolved exe/ico / MSI ProductIcon)
    if let Some(src_raw) = req.icon_source.as_deref() {
        let parsed =
            parse_windows_icon_path(src_raw).unwrap_or_else(|| normalize_windows_path(src_raw));
        if !parsed.is_empty() && !is_generic_windows_host(&parsed) {
            if let Some(url) = extract_windows_file_icon(Path::new(&parsed)) {
                return Some(url);
            }
            if let Some(url) = mirror_program_files_path(&parsed)
                .and_then(|m| extract_windows_file_icon(Path::new(&m)))
            {
                return Some(url);
            }
        }
    }

    // 2. Primary executable or .ico inside install_location (and mirrored Program Files)
    if let Some(loc_raw) = req.install_location.as_deref() {
        let loc = normalize_windows_path(loc_raw);
        let mut dirs = vec![loc];
        if let Some(mirrored) = mirror_program_files_path(&dirs[0]) {
            dirs.push(mirrored);
        }
        for dir_str in &dirs {
            if let Some(url) = try_dir(Path::new(dir_str)) {
                return Some(url);
            }
        }
    }

    // 3. Parent/grandparent directory of uninstaller (e.g., Chrome Application/<ver>/Installer/setup.exe),
    //    then the uninstaller file itself (non-generic only).
    if let Some(resolved) = req
        .uninstall_command
        .as_deref()
        .and_then(parse_uninstall_command)
        .map(|(prog, _)| resolve_windows_uninstaller_path(&prog, req.install_location.as_deref()))
        .filter(|r| !r.is_empty() && !is_generic_windows_host(r))
    {
        let uninst_path = Path::new(&resolved);
        if let Some(parent) = uninst_path.parent() {
            if let Some(url) = find_primary_exe_in_dir(parent, app_name)
                .and_then(|exe| extract_windows_file_icon(&exe))
            {
                return Some(url);
            }
            if let Some(url) = parent
                .parent()
                .and_then(|gp| find_primary_exe_in_dir(gp, app_name))
                .and_then(|exe| extract_windows_file_icon(&exe))
            {
                return Some(url);
            }
        }
        if let Some(url) = extract_windows_file_icon(uninst_path) {
            return Some(url);
        }
    }

    // 4. Standard Windows install directories fallback (e.g. Chrome MSI with empty InstallLocation)
    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(var) {
            let p = std::path::PathBuf::from(val);
            if var == "LOCALAPPDATA" {
                roots.push(p.join("Programs"));
            }
            roots.push(p);
        }
    }
    find_exe_in_standard_windows_dirs(app_name, "", &roots)
        .and_then(|exe| extract_windows_file_icon(&exe))
}

#[cfg(target_os = "macos")]
fn extract_macos_icon(req: &IconRequest) -> Option<String> {
    use icns::{IconFamily, IconType};
    use std::io::BufReader;

    let src = req.icon_source.as_deref()?;
    let path = Path::new(src);
    if !path.is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let family = IconFamily::read(BufReader::new(file)).ok()?;

    let preferred = [
        IconType::RGBA32_128x128,
        IconType::RGBA32_64x64,
        IconType::RGBA32_32x32,
        IconType::RGBA32_256x256,
        IconType::RGB24_128x128,
        IconType::RGB24_48x48,
        IconType::RGB24_32x32,
    ];

    let image = preferred
        .iter()
        .find_map(|t| family.get_icon_with_type(*t).ok())
        .or_else(|| {
            family
                .available_icons()
                .into_iter()
                .find_map(|t| family.get_icon_with_type(t).ok())
        })?;

    let mut png_bytes = Vec::new();
    image.write_png(&mut png_bytes).ok()?;
    if png_bytes.is_empty() {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(png_bytes)
    ))
}

#[cfg(target_os = "linux")]
fn extract_linux_icon(req: &IconRequest) -> Option<String> {
    let icon_name = req.icon_source.as_deref()?.trim();
    if icon_name.is_empty() {
        return None;
    }

    let mut search_dirs: Vec<std::path::PathBuf> = vec![
        "/usr/share/icons/hicolor/128x128/apps".into(),
        "/usr/share/icons/hicolor/64x64/apps".into(),
        "/usr/share/icons/hicolor/48x48/apps".into(),
        "/usr/share/icons/hicolor/scalable/apps".into(),
        "/usr/share/pixmaps".into(),
        "/var/lib/flatpak/exports/share/icons/hicolor/128x128/apps".into(),
        "/var/lib/flatpak/exports/share/icons/hicolor/64x64/apps".into(),
        "/var/lib/flatpak/exports/share/icons/hicolor/scalable/apps".into(),
    ];

    if let Some(home) = crate::scanner::home_dir() {
        search_dirs.push(home.join(".local/share/icons/hicolor/128x128/apps"));
        search_dirs.push(home.join(".local/share/icons/hicolor/64x64/apps"));
        search_dirs.push(home.join(".local/share/icons/hicolor/48x48/apps"));
        search_dirs.push(home.join(".local/share/icons/hicolor/scalable/apps"));
    }

    for dir in search_dirs {
        for ext in ["png", "svg"] {
            let candidate = dir.join(format!("{icon_name}.{ext}"));
            if let Some(url) = encode_image_file_as_data_url(&candidate) {
                return Some(url);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn encodes_png_svg_and_ico_files_and_rejects_directories() {
        let dir = TempDir::new().unwrap();
        let svg_path = dir.path().join("app.svg");
        fs::write(&svg_path, r#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#).unwrap();

        let svg_url = encode_image_file_as_data_url(&svg_path).unwrap();
        assert!(svg_url.starts_with("data:image/svg+xml;base64,"));

        let png_path = dir.path().join("app.png");
        fs::write(&png_path, [137u8, 80, 78, 71, 13, 10, 26, 10]).unwrap();
        let png_url = encode_image_file_as_data_url(&png_path).unwrap();
        assert!(png_url.starts_with("data:image/png;base64,"));

        let ico_path = dir.path().join("app.ico");
        fs::write(&ico_path, [0u8, 0, 1, 0, 1, 0]).unwrap();
        let ico_url = encode_image_file_as_data_url(&ico_path).unwrap();
        assert!(ico_url.starts_with("data:image/x-icon;base64,"));

        // Extensionless MSI cached icon (e.g. C:\Windows\Installer\{GUID}\ARPPRODUCTICON)
        let msi_ico = dir.path().join("ARPPRODUCTICON");
        fs::write(&msi_ico, [0u8, 0, 1, 0, 1, 0, 16, 16]).unwrap();
        let msi_ico_url = encode_image_file_as_data_url(&msi_ico).unwrap();
        assert!(msi_ico_url.starts_with("data:image/x-icon;base64,"));

        let msi_png = dir.path().join("ARPPRODUCTPNG");
        fs::write(&msi_png, [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
        let msi_png_url = encode_image_file_as_data_url(&msi_png).unwrap();
        assert!(msi_png_url.starts_with("data:image/png;base64,"));

        let txt_path = dir.path().join("ignored.txt");
        fs::write(&txt_path, "nope").unwrap();
        assert!(encode_image_file_as_data_url(&txt_path).is_none());

        // Directories must never be encoded or accepted as icon files
        assert!(encode_image_file_as_data_url(dir.path()).is_none());
    }
}
