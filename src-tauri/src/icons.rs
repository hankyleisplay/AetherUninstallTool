use std::fs;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;

use crate::models::IconRequest;

const MAX_PNG_BYTES: u64 = 512 * 1024;
const MAX_SVG_BYTES: u64 = 256 * 1024;

/// Encodes a local PNG or SVG file as a `data:` URL when within size limits.
pub fn encode_image_file_as_data_url(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    let (mime, max_bytes) = match ext.as_str() {
        "png" => ("image/png", MAX_PNG_BYTES),
        "svg" => ("image/svg+xml", MAX_SVG_BYTES),
        _ => return None,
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
    // 1. Direct PNG / SVG file fast-path on all platforms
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
fn extract_windows_icon(req: &IconRequest) -> Option<String> {
    use crate::scanner::parsers::{
        is_generic_windows_host, normalize_windows_path, parse_uninstall_command,
    };
    use windows_icons::{get_icon_base64_by_path_with_size, IconSize};

    let mut candidates = Vec::new();
    if let Some(src) = req.icon_source.as_deref() {
        let cleaned = normalize_windows_path(src);
        if !cleaned.is_empty() {
            candidates.push(cleaned);
        }
    }
    if let Some(loc) = req.install_location.as_deref() {
        let cleaned = normalize_windows_path(loc);
        if !cleaned.is_empty() {
            candidates.push(cleaned);
        }
    }
    if let Some(cmd) = req.uninstall_command.as_deref() {
        if let Some((prog, _)) = parse_uninstall_command(cmd) {
            let cleaned = normalize_windows_path(&prog);
            if !cleaned.is_empty() {
                candidates.push(cleaned);
            }
        }
    }

    for candidate in candidates {
        if is_generic_windows_host(&candidate) {
            continue;
        }
        let path = Path::new(&candidate);
        if !path.exists() {
            continue;
        }
        if let Some(url) = encode_image_file_as_data_url(path) {
            return Some(url);
        }
        if let Ok(b64) = get_icon_base64_by_path_with_size(path, IconSize::Medium) {
            if !b64.is_empty() {
                return Some(format!("data:image/png;base64,{b64}"));
            }
        }
    }
    None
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
    fn encodes_png_and_svg_files_to_data_urls() {
        let dir = TempDir::new().unwrap();
        let svg_path = dir.path().join("app.svg");
        fs::write(&svg_path, r#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#).unwrap();

        let svg_url = encode_image_file_as_data_url(&svg_path).unwrap();
        assert!(svg_url.starts_with("data:image/svg+xml;base64,"));

        let png_path = dir.path().join("app.png");
        fs::write(&png_path, [137u8, 80, 78, 71, 13, 10, 26, 10]).unwrap();
        let png_url = encode_image_file_as_data_url(&png_path).unwrap();
        assert!(png_url.starts_with("data:image/png;base64,"));

        let txt_path = dir.path().join("ignored.txt");
        fs::write(&txt_path, "nope").unwrap();
        assert!(encode_image_file_as_data_url(&txt_path).is_none());
    }
}
