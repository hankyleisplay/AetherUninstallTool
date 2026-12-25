use crate::error::AppError;
use crate::models::DemoSandboxResult;

#[cfg(target_os = "windows")]
mod platform {
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};

    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    use crate::error::AppError;
    use crate::models::DemoSandboxResult;
    use crate::safety::validate_deletable_path;
    use crate::scanner::home_dir;

    const DEMO_REG_TEST: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AetherTestDemo";
    const DEMO_REG_BROKEN: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AetherBrokenDemo";
    const DEMO_ICON_BYTES: &[u8] = include_bytes!("../icons/icon.ico");

    fn env_path(var: &str) -> Result<PathBuf, AppError> {
        let val = std::env::var(var)
            .map_err(|_| AppError::NotFound(format!("Environment variable {var} is not set")))?;
        Ok(PathBuf::from(val))
    }

    fn write_sized_file(path: &Path, size_bytes: u64) -> Result<(), AppError> {
        let file = File::create(path)?;
        file.set_len(size_bytes)?;
        Ok(())
    }

    pub fn create_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let local_app_data = env_path("LOCALAPPDATA")?;
        let app_data = env_path("APPDATA")?;

        // 1. Aether Test Demo (healthy uninstaller + icon + leftovers)
        let demo_dir = local_app_data.join("AetherTestDemo");
        let demo_cache_dir = local_app_data.join("AetherTestDemoCache");
        let demo_cfg_dir = app_data.join("AetherTestDemo");
        fs::create_dir_all(&demo_dir)?;
        fs::create_dir_all(&demo_cache_dir)?;
        fs::create_dir_all(&demo_cfg_dir)?;

        let icon_path = demo_dir.join("AetherTestDemo.ico");
        fs::write(&icon_path, DEMO_ICON_BYTES)?;
        write_sized_file(&demo_dir.join("payload.bin"), 16 * 1024 * 1024)?;

        let demo_dir_str = demo_dir.to_string_lossy().into_owned();
        let icon_path_str = icon_path.to_string_lossy().into_owned();
        let uninst_path = demo_dir.join("uninstall.cmd");
        let uninst_script = super::build_windows_demo_uninstall_script(DEMO_REG_TEST);
        fs::write(&uninst_path, uninst_script)?;

        fs::write(
            demo_cfg_dir.join("settings.json"),
            r#"{"app":"AetherTestDemo","sandbox":true}"#,
        )?;
        write_sized_file(&demo_cache_dir.join("cache.bin"), 4 * 1024 * 1024)?;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key_test, _) = hkcu.create_subkey(DEMO_REG_TEST)?;
        key_test.set_value("DisplayName", &"Aether Test Demo")?;
        key_test.set_value("Publisher", &"Aether Test Lab")?;
        key_test.set_value("DisplayVersion", &"1.0.0")?;
        key_test.set_value("InstallDate", &"20261220")?;
        key_test.set_value("EstimatedSize", &20480u32)?;
        key_test.set_value("InstallLocation", &demo_dir_str)?;
        key_test.set_value("DisplayIcon", &icon_path_str)?;
        let cmd_val = format!("\"{}\"", uninst_path.to_string_lossy());
        key_test.set_value("UninstallString", &cmd_val)?;
        key_test.set_value("QuietUninstallString", &cmd_val)?;

        // 2. Aether Broken Path Demo (missing uninstaller to test Broken Entries & Force Remove)
        let broken_dir = local_app_data.join("AetherBrokenDemo");
        let broken_dir_str = broken_dir.to_string_lossy().into_owned();
        let broken_cfg_dir = app_data.join("AetherBrokenDemo");
        fs::create_dir_all(&broken_dir)?;
        fs::create_dir_all(&broken_cfg_dir)?;
        fs::write(
            broken_dir.join("readme.txt"),
            "Sandbox fixture with an intentionally missing uninstaller executable.",
        )?;
        write_sized_file(&broken_dir.join("data.bin"), 2 * 1024 * 1024)?;
        fs::write(
            broken_cfg_dir.join("stale-config.json"),
            r#"{"app":"AetherBrokenDemo","broken":true}"#,
        )?;

        let missing_uninst = broken_dir.join("missing-uninstaller.exe");
        let (key_broken, _) = hkcu.create_subkey(DEMO_REG_BROKEN)?;
        key_broken.set_value("DisplayName", &"Aether Broken Path Demo")?;
        key_broken.set_value("Publisher", &"Aether Test Lab")?;
        key_broken.set_value("DisplayVersion", &"0.9.0")?;
        key_broken.set_value("InstallDate", &"20261220")?;
        key_broken.set_value("EstimatedSize", &2048u32)?;
        key_broken.set_value("InstallLocation", &broken_dir_str)?;
        key_broken.set_value(
            "UninstallString",
            &format!("\"{}\"", missing_uninst.to_string_lossy()),
        )?;

        Ok(DemoSandboxResult {
            affected_count: 2,
            message: "Created 2 Windows sandbox demo apps in HKCU and AppData.".to_string(),
        })
    }

    pub fn cleanup_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let mut count = 0usize;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for reg_sub in [DEMO_REG_TEST, DEMO_REG_BROKEN] {
            if hkcu.delete_subkey_all(reg_sub).is_ok() {
                count += 1;
            }
        }

        let home = home_dir();
        if let Ok(local_app_data) = env_path("LOCALAPPDATA") {
            for folder in ["AetherTestDemo", "AetherTestDemoCache", "AetherBrokenDemo"] {
                let target = local_app_data.join(folder);
                if target.exists() && validate_deletable_path(&target, home.as_deref()).is_ok() {
                    let _ = fs::remove_dir_all(&target);
                }
            }
        }
        if let Ok(app_data) = env_path("APPDATA") {
            for folder in ["AetherTestDemo", "AetherBrokenDemo"] {
                let target = app_data.join(folder);
                if target.exists() && validate_deletable_path(&target, home.as_deref()).is_ok() {
                    let _ = fs::remove_dir_all(&target);
                }
            }
        }

        Ok(DemoSandboxResult {
            affected_count: count,
            message: "Cleaned up Windows sandbox demo apps.".to_string(),
        })
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs::{self, File};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use crate::error::AppError;
    use crate::models::DemoSandboxResult;
    use crate::safety::validate_deletable_path;
    use crate::scanner::home_dir;

    const DEMO_ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

    fn write_sized_file(path: &Path, size_bytes: u64) -> Result<(), AppError> {
        let file = File::create(path)?;
        file.set_len(size_bytes)?;
        Ok(())
    }

    pub fn create_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let home = home_dir().ok_or_else(|| AppError::NotFound("HOME directory not found".to_string()))?;

        let apps_dir = home.join(".local/share/applications");
        let demo_dir = home.join(".local/share/aether-demo/AetherTestDemo");
        let demo_cfg = home.join(".config/AetherTestDemo");
        let demo_cache = home.join(".cache/AetherTestDemo");
        let broken_cfg = home.join(".config/AetherBrokenDemo");

        for dir in [&apps_dir, &demo_dir, &demo_cfg, &demo_cache, &broken_cfg] {
            fs::create_dir_all(dir)?;
        }

        let icon_path = demo_dir.join("icon.png");
        fs::write(&icon_path, DEMO_ICON_PNG)?;
        write_sized_file(&demo_dir.join("payload.bin"), 16 * 1024 * 1024)?;

        let run_script = demo_dir.join("run.sh");
        fs::write(&run_script, "#!/bin/sh\necho 'Aether Test Demo'\n")?;
        let mut perms = fs::metadata(&run_script)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&run_script, perms)?;

        fs::write(
            demo_cfg.join("settings.json"),
            r#"{"app":"AetherTestDemo","sandbox":true}"#,
        )?;
        write_sized_file(&demo_cache.join("cache.bin"), 4 * 1024 * 1024)?;
        fs::write(
            broken_cfg.join("stale.json"),
            r#"{"app":"AetherBrokenDemo","broken":true}"#,
        )?;

        let test_desktop = apps_dir.join("aether-test-demo.desktop");
        fs::write(
            &test_desktop,
            format!(
                "[Desktop Entry]\nType=Application\nName=Aether Test Demo\nComment=Aether Test Lab\nExec={}\nIcon={}\nStartupWMClass=AetherTestDemo\nTerminal=false\n",
                run_script.display(),
                icon_path.display(),
            ),
        )?;

        let broken_desktop = apps_dir.join("aether-broken-demo.desktop");
        fs::write(
            &broken_desktop,
            "[Desktop Entry]\nType=Application\nName=Aether Broken Path Demo\nComment=Aether Test Lab\nExec=/nonexistent/aether-broken-demo/missing-bin\nStartupWMClass=AetherBrokenDemo\nTerminal=false\n",
        )?;

        Ok(DemoSandboxResult {
            affected_count: 2,
            message: "Created 2 Linux sandbox demo entries under your home directory.".to_string(),
        })
    }

    pub fn cleanup_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let home = home_dir().ok_or_else(|| AppError::NotFound("HOME directory not found".to_string()))?;
        let mut count = 0usize;

        for rel in [
            ".local/share/applications/aether-test-demo.desktop",
            ".local/share/applications/aether-broken-demo.desktop",
        ] {
            let p = home.join(rel);
            if p.exists() && validate_deletable_path(&p, Some(&home)).is_ok() {
                let _ = fs::remove_file(&p);
                count += 1;
            }
        }

        for rel in [
            ".local/share/aether-demo",
            ".config/AetherTestDemo",
            ".cache/AetherTestDemo",
            ".config/AetherBrokenDemo",
        ] {
            let p = home.join(rel);
            if p.exists() && validate_deletable_path(&p, Some(&home)).is_ok() {
                let _ = fs::remove_dir_all(&p);
            }
        }

        Ok(DemoSandboxResult {
            affected_count: count,
            message: "Cleaned up Linux sandbox demo entries.".to_string(),
        })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs::{self, File};
    use std::path::Path;

    use crate::error::AppError;
    use crate::models::DemoSandboxResult;
    use crate::safety::validate_deletable_path;
    use crate::scanner::home_dir;

    const DEMO_ICON_ICNS: &[u8] = include_bytes!("../icons/icon.icns");

    fn write_sized_file(path: &Path, size_bytes: u64) -> Result<(), AppError> {
        let file = File::create(path)?;
        file.set_len(size_bytes)?;
        Ok(())
    }

    pub fn create_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let home = home_dir().ok_or_else(|| AppError::NotFound("HOME directory not found".to_string()))?;
        let app_dir = home.join("Applications/Aether Test Demo.app");
        let macos_dir = app_dir.join("Contents/MacOS");
        let res_dir = app_dir.join("Contents/Resources");
        let support_dir = home.join("Library/Application Support/AetherTestDemo");
        let cache_dir = home.join("Library/Caches/AetherTestDemo");

        for dir in [&macos_dir, &res_dir, &support_dir, &cache_dir] {
            fs::create_dir_all(dir)?;
        }

        fs::write(
            app_dir.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Aether Test Demo</string>
  <key>CFBundleIdentifier</key>
  <string>com.aethertestlab.AetherTestDemo</string>
  <key>CFBundleShortVersionString</key>
  <string>1.0.0</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
</dict>
</plist>"#,
        )?;
        fs::write(res_dir.join("icon.icns"), DEMO_ICON_ICNS)?;
        write_sized_file(&macos_dir.join("payload.bin"), 16 * 1024 * 1024)?;
        fs::write(
            support_dir.join("settings.json"),
            r#"{"app":"AetherTestDemo","sandbox":true}"#,
        )?;
        write_sized_file(&cache_dir.join("cache.bin"), 4 * 1024 * 1024)?;

        Ok(DemoSandboxResult {
            affected_count: 1,
            message: "Created macOS sandbox demo bundle in ~/Applications.".to_string(),
        })
    }

    pub fn cleanup_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
        let home = home_dir().ok_or_else(|| AppError::NotFound("HOME directory not found".to_string()))?;
        let mut count = 0usize;
        for rel in [
            "Applications/Aether Test Demo.app",
            "Library/Application Support/AetherTestDemo",
            "Library/Caches/AetherTestDemo",
        ] {
            let p = home.join(rel);
            if p.exists() && validate_deletable_path(&p, Some(&home)).is_ok() {
                let _ = fs::remove_dir_all(&p);
                count += 1;
            }
        }
        Ok(DemoSandboxResult {
            affected_count: count,
            message: "Cleaned up macOS sandbox demo bundle.".to_string(),
        })
    }
}

/// Builds the Windows `uninstall.cmd` script for `Aether Test Demo`.
///
/// Resolves its own directory in native Unicode, moves CWD to `%TEMP%`, deletes the HKCU
/// uninstall key, and runs `rmdir` + `exit 0` inside a single parenthesized block so `cmd.exe`
/// parses the block into memory before removing the script file itself.
pub fn build_windows_demo_uninstall_script(reg_subkey: &str) -> String {
    format!(
        "@echo off\r\nsetlocal\r\nfor %%I in (\"%~dp0.\") do set \"DEMO_DIR=%%~fI\"\r\ncd /d \"%TEMP%\"\r\nreg delete \"HKCU\\{reg_subkey}\" /f >nul 2>&1\r\n(\r\n  rmdir /s /q \"%DEMO_DIR%\" >nul 2>&1\r\n  exit 0\r\n)\r\n"
    )
}

/// Creates harmless user-scoped sandbox demo applications for safe UI/uninstall testing.
pub fn create_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
    platform::create_demo_test_apps()
}

/// Removes all sandbox demo applications created by [`create_demo_test_apps`].
pub fn cleanup_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
    platform::cleanup_demo_test_apps()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_demo_uninstall_script_uses_parenthesized_self_delete_block() {
        let script = build_windows_demo_uninstall_script(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AetherTestDemo",
        );
        assert!(script.contains(r#"for %%I in ("%~dp0.") do set "DEMO_DIR=%%~fI""#));
        assert!(script.contains("cd /d \"%TEMP%\""));
        assert!(!script.contains("exit /b"));
        let block_start = script.find("(\r\n").expect("parenthesized block start");
        let block_end = script.find("\r\n)").expect("parenthesized block end");
        let block = &script[block_start..block_end];
        assert!(block.contains(r#"rmdir /s /q "%DEMO_DIR%" >nul 2>&1"#));
        assert!(block.contains("exit 0"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_demo_uninstall_script_exits_zero_and_removes_dir() {
        use std::fs;
        use std::process::Command;

        let temp = tempfile::TempDir::new().unwrap();
        let demo_dir = temp.path().join("AetherTestDemo");
        fs::create_dir_all(&demo_dir).unwrap();
        fs::write(demo_dir.join("payload.bin"), b"demo").unwrap();
        fs::write(demo_dir.join("AetherTestDemo.ico"), b"ico").unwrap();
        let uninst_path = demo_dir.join("uninstall.cmd");
        let script =
            build_windows_demo_uninstall_script(r"SOFTWARE\AetherUninstallToolUnitTestNonexistent");
        fs::write(&uninst_path, script).unwrap();

        let output = Command::new("cmd.exe")
            .args(["/D", "/C", "call"])
            .arg(&uninst_path)
            .current_dir(&demo_dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "expected exit 0, got {:?}; stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(0));
        assert!(!demo_dir.exists(), "demo_dir should be deleted");
    }
}
