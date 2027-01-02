// SPDX-License-Identifier: GPL-3.0-only
// Adapted from fursonek/Smooth by the Smooth contributors. Modified for Pilune in 2027.
use super::{PKEY_APPUSERMODEL_PACKAGEFULLNAME, location_target, parse_guid, resolve_system_tool_path, shell_exec_file};
use crate::{
    apps,
    status::{enum_subkeys, read_reg_string, read_reg_u32},
};
use std::path::Path;
use windows::{
    Management::Deployment::PackageManager,
    Win32::{
        Foundation::ERROR_CANCELLED,
        Storage::Packaging::Appx::{GetStagedPackageOrigin, PackageOrigin, PackageOrigin_Inbox},
        System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW},
        UI::{
            Shell::{IShellItem2, SHCreateItemFromParsingName},
            WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO, MessageBoxW},
        },
    },
    core::{HSTRING, Result, w},
};

fn confirm(name: &str, target: &str) -> bool {
    let title = pilune_core::t!("Gỡ cài đặt", "Uninstall");
    let text = HSTRING::from(format!("{title} — {name}?\n\n{target}"));
    // SAFETY: Both strings outlive the modal dialog. No is the default.
    unsafe { MessageBoxW(None, &text, &HSTRING::from(title), MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND) == IDYES }
}

fn package(id: &str) -> Option<String> {
    let path = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    // SAFETY: The caller initialized COM. The property is a shell-allocated string.
    let full = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&path, None).ok()?;
        apps::take_cotask_pwstr(item.GetString(&PKEY_APPUSERMODEL_PACKAGEFULLNAME).ok()?)?
    };
    if full.is_empty() || full.starts_with("Microsoft.SecHealthUI_") || full.starts_with("Microsoft.DesktopAppInstaller_") {
        return None;
    }
    let mut origin = PackageOrigin::default();
    // SAFETY: Query only the package resolved by the shell for this item.
    let known = unsafe { GetStagedPackageOrigin(&HSTRING::from(&full), &mut origin) }.is_ok();
    (known && origin != PackageOrigin_Inbox).then_some(full)
}

pub(super) fn open(id: &str, name: &str) -> Result<()> {
    let fallback = || shell_exec_file(w!("open"), "ms-settings:appsfeatures", None, None);
    if id.contains('!') && !super::looks_like_fs_path(id) {
        let Some(full) = package(id) else { return fallback() };
        if !confirm(if name.is_empty() { id } else { name }, &full) {
            return Ok(());
        }
        let result = PackageManager::new()?.RemovePackageAsync(&HSTRING::from(full))?.join()?;
        return result.ExtendedErrorCode()?.ok();
    }
    let target = location_target(id).unwrap_or_default();
    let file = if id.to_ascii_lowercase().contains("_crx_") {
        String::new()
    } else {
        target.to_string_lossy().to_lowercase()
    };
    let Some(entry) = choose(name, &file, entries()) else {
        return fallback();
    };
    let Some((exe, args)) = command(&entry.command) else {
        return fallback();
    };
    if !confirm(&entry.name, &exe) {
        return Ok(());
    }
    match shell_exec_file(w!("open"), &exe, None, Some(&args)) {
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
        result => result,
    }
}

#[derive(Default)]
struct Entry {
    name: String,
    folder: String,
    icon: String,
    command: String,
}

fn entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for path in [
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ] {
            let mut key = HKEY::default();
            // SAFETY: Read-only access. The handle is closed immediately after enumeration.
            if unsafe { RegOpenKeyExW(root, &HSTRING::from(path), Some(0), KEY_READ, &mut key) }.is_err() {
                continue;
            }
            let keys = enum_subkeys(key);
            // SAFETY: This is the handle successfully opened above.
            unsafe {
                let _ = RegCloseKey(key);
            }
            for k in keys {
                let sub = format!(r"{path}\{k}");
                let text = |v| read_reg_string(root, &sub, v).unwrap_or_default();
                let flag = |v| read_reg_u32(root, &sub, v) == Some(1);
                let name = text("DisplayName");
                if name.is_empty() || flag("SystemComponent") || flag("NoRemove") || !text("ParentKeyName").is_empty() {
                    continue;
                }
                let mut command = text("UninstallString");
                if command.is_empty() && flag("WindowsInstaller") {
                    command = format!("msiexec.exe /X{k}");
                }
                if !command.is_empty() {
                    entries.push(Entry {
                        name,
                        folder: text("InstallLocation"),
                        icon: text("DisplayIcon"),
                        command,
                    });
                }
            }
        }
    }
    entries
}

fn normalized(path: &str) -> String {
    apps::expand_env_vars(path.trim().trim_matches('"'))
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn choose(name: &str, file: &str, entries: Vec<Entry>) -> Option<Entry> {
    let name = name.trim().to_lowercase();
    let mut best = None;
    let mut highest = (false, false, 0);
    for entry in entries {
        let mut folder = normalized(&entry.folder);
        // Older uninstallers often register only the tool beside the app.
        if folder.is_empty()
            && let Some((exe, _)) = split(&entry.command)
            && let Some((dir, _)) = normalized(exe).rsplit_once('\\')
            && file.rsplit_once('\\').is_some_and(|(parent, _)| parent == dir)
        {
            folder = dir.to_owned();
        }
        let icon = entry
            .icon
            .rsplit_once(',')
            .filter(|(_, s)| s.trim().parse::<i32>().is_ok())
            .map_or(entry.icon.as_str(), |(p, _)| p);
        let exact = !name.is_empty() && name == entry.name.trim().to_lowercase();
        let same_exe = !file.is_empty() && file == normalized(icon);
        let shared = [
            "program files",
            "program files (x86)",
            "users",
            "windows",
            "programs",
            "games",
            "apps",
            "local",
            "roaming",
            "common files",
            "desktop",
            "downloads",
            "temp",
            "programdata",
            "appdata",
            "package cache",
        ];
        let inside = folder.split('\\').nth(1) != Some("windows")
            && folder.rsplit_once('\\').is_some_and(|(_, leaf)| !shared.contains(&leaf))
            && file.strip_prefix(&folder).is_some_and(|s| s.starts_with('\\'));
        if !same_exe && !inside && (!exact || (!file.is_empty() && !folder.is_empty())) {
            continue;
        }
        let score = (same_exe, exact, if inside { folder.len() } else { 0 });
        if score > highest {
            highest = score;
            best = Some(entry);
        } else if score == highest && best.as_ref().is_some_and(|e| e.command != entry.command) {
            best = None;
        }
    }
    best
}

fn split(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.chars().any(|c| c.is_control() && c != '\t') {
        return None;
    }
    let (program, args) = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"')?
    } else {
        let end = line
            .char_indices()
            .filter(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .chain([line.len()])
            .find(|&i| {
                let part = &line[..i];
                part.eq_ignore_ascii_case("msiexec") || part.to_ascii_lowercase().ends_with(".exe")
            })?;
        line.split_at(end)
    };
    Some((program, args.trim()))
}

// Only launch a local executable or the system MSI client. Never pass a registry line to a shell.
fn command(line: &str) -> Option<(String, String)> {
    let (program, args) = split(line)?;
    let program = apps::expand_env_vars(program);
    let leaf = Path::new(&program).file_name()?.to_str()?.to_ascii_lowercase();
    if matches!(leaf.as_str(), "msiexec.exe" | "msiexec") {
        if !matches!(args.get(..2)?.to_ascii_lowercase().as_str(), "/x" | "/i") {
            return None;
        }
        let product = args[2..].trim();
        if product.len() != 38 || !product.is_ascii() {
            return None;
        }
        parse_guid(product.strip_prefix('{')?.strip_suffix('}')?)?;
        return Some((resolve_system_tool_path("msiexec.exe")?, format!("/X{product}")));
    }
    let path = Path::new(&program);
    if !path.is_absolute()
        || program.starts_with(['\\', '/'])
        || !leaf.ends_with(".exe")
        || matches!(
            leaf.as_str(),
            "cmd.exe" | "powershell.exe" | "pwsh.exe" | "wscript.exe" | "cscript.exe" | "mshta.exe"
        )
        || !path.is_file()
    {
        return None;
    }
    Some((program, args.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, folder: &str, command: &str) -> Entry {
        Entry {
            name: name.into(),
            folder: folder.into(),
            command: command.into(),
            ..Default::default()
        }
    }

    #[test]
    fn exact_program_beats_names_and_conflicting_entries_fall_back() {
        let file = r"c:\apps\tool\tool.exe";
        assert!(choose("Tool", file, vec![entry("Tool 2.0", "", r#""C:\Apps\Tool\remove.exe" /uninstall"#)]).is_some());
        assert!(
            choose(
                "Editor",
                r"c:\downloads\editor.exe",
                vec![entry("Other", "", r"C:\Downloads\other.exe")]
            )
            .is_none()
        );
        let entries = vec![
            entry("Tool", "", "old"),
            entry("Tool", r"C:\Apps\Tools", "other"),
            Entry {
                icon: format!("\"{file}\",0"),
                ..entry("Tool 2.0", "", "right")
            },
        ];
        assert_eq!(choose("Tool", file, entries).unwrap().command, "right");
        assert!(choose("Tool", file, vec![entry("Tool", "", "one"), entry("Tool", "", "two")]).is_none());
        assert!(choose("Tool", file, vec![entry("Tool", r"C:\Apps\Tools", "other")]).is_none());
        assert!(choose("Tool", file, vec![entry("Other", r"C:\Apps", "other")]).is_none());
        assert_eq!(
            choose("Tool", file, vec![entry("Tool 2.0", r"C:\Apps\Tool\", "right")])
                .unwrap()
                .command,
            "right"
        );
    }

    #[test]
    fn interactive_msi_only_accepts_a_product_code() {
        let code = "{12345678-1234-1234-1234-1234567890ab}";
        for prefix in ["MsiExec.exe /I", "msiexec /x ", r#""C:\Windows\System32\msiexec.exe" /X"#] {
            let (exe, args) = command(&format!("{prefix}{code}")).unwrap();
            assert!(exe.ends_with("msiexec.exe"));
            assert_eq!(args, format!("/X{code}"));
        }
        for bad in [
            "msiexec /X{bad}",
            "msiexec /I sample.msi",
            "cmd.exe /c other",
            r"\\server\share\remove.exe",
            "relative.exe",
            "",
        ] {
            assert!(command(bad).is_none());
        }
    }

    #[test]
    fn quoted_and_unquoted_paths_keep_the_uninstaller_arguments() {
        let dir = std::env::temp_dir().join(format!("Pilune example {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("remove.exe");
        std::fs::write(&file, []).unwrap();
        let path = file.to_str().unwrap();
        for exe in [format!("\"{path}\""), path.to_owned()] {
            let pair = command(&format!(r#"{exe} --remove "example app""#)).unwrap();
            assert_eq!(pair, (path.to_owned(), r#"--remove "example app""#.into()));
        }
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
