//! Cài đặt và gỡ cài đặt Pilune cho người dùng hiện tại.
//!
//! Mọi đường dẫn và khoá registry đều nhận qua [`Target`] để kiểm thử chạy trên thư mục tạm và khoá tạm
//! `HKCU\Software\Pilune-thu-<pid>`, không chạm bản Pilune đang chạy của máy.

use pilune_core::{t, tf};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
    FreeLibrary, HANDLE, HMODULE, RPC_E_CHANGED_MODE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    WIN32_ERROR,
};
use windows::Win32::Security::Credentials::{
    CRED_TYPE, CREDENTIALW, CredDeleteW, CredEnumerateW, CredFree,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, ReleaseMutex, SetEvent,
    WaitForSingleObject,
};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TDF_ALLOW_DIALOG_CANCELLATION,
};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_RoamingAppData, IShellLinkW,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDOK, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface, PCWSTR, s, w};

const PILUNE_EXE_NAME: &str = "pilune.exe";
const CLEAN_EXE_NAME: &str = "pilune-clean.exe";
const SHORTCUT_NAME: &str = "Pilune.lnk";

const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Pilune";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const STOP_EVENT: &str = "Local\\Pilune.Guard.Stop";
const GUARD_LOCK: &str = "Local\\Pilune.Guard.Lock";
const WORKER_LOCK: &str = "Local\\Pilune.Guard.Worker";

/// Hai file chạy nhúng trong bộ cài.
#[derive(Clone, Copy)]
pub struct Binaries<'a> {
    pub pilune: &'a [u8],
    pub clean: &'a [u8],
}

/// Lựa chọn chạy cùng Windows khi cài đặt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Autostart {
    /// Đặt đúng theo giá trị này.
    Set(bool),
    /// Cập nhật thì giữ lựa chọn cũ (và sửa đường dẫn nếu đang bật); cài mới thì dùng giá trị mặc định này.
    KeepOnUpdate(bool),
}

/// Tham số cài đặt.
#[derive(Clone, Copy, Debug)]
pub struct InstallOptions {
    pub autostart: Autostart,
    /// Code of the language picked in the setup, or `None` to keep the current setting.
    pub language: Option<&'static str>,
    pub stop_timeout: Duration,
    pub copy_timeout: Duration,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            autostart: Autostart::KeepOnUpdate(true),
            language: None,
            stop_timeout: Duration::from_secs(10),
            copy_timeout: Duration::from_secs(5),
        }
    }
}

/// Tham số gỡ cài đặt.
#[derive(Clone, Copy, Debug)]
pub struct UninstallOptions {
    pub remove_data: bool,
    pub stop_timeout: Duration,
}

impl Default for UninstallOptions {
    fn default() -> Self {
        Self {
            remove_data: false,
            stop_timeout: Duration::from_secs(10),
        }
    }
}

/// Kết quả hộp thoại hỏi người dùng khi gỡ cài đặt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub proceed: bool,
    pub remove_data: bool,
}

/// Đích cài và gỡ. Dùng [`Target::real`] khi chạy thật, truyền đích tạm khi kiểm thử.
#[derive(Clone, Debug)]
pub struct Target {
    pub install_dir: PathBuf,
    pub start_menu_dir: PathBuf,
    pub uninstall_key: String,
    pub run_key: String,
    /// Tác vụ chạy lúc đăng nhập. Rỗng thì chỉ dùng khoá Run.
    pub startup_task: String,
    pub hook_configs: Vec<(String, PathBuf)>,
    pub roaming_dir: PathBuf,
    pub local_dir: PathBuf,
    pub cred_prefix: String,
    pub stop_event: String,
    pub guard_lock: String,
    pub worker_lock: String,
    pub restore_taskbar: bool,
    pub launch_after: bool,
}

fn folder_error() -> String {
    t!("Chọn thư mục cục bộ có quyền ghi, ngoài thư mục hệ thống. Thư mục Pilune phải trống hoặc là bản đang cài.",
       "Choose a writable local folder outside system folders. The Pilune folder must be empty or the current installation.").into()
}

// Hold directory handles without delete sharing through the copy and registration.
fn check_folder(dir: &Path, registered: bool) -> Result<Vec<File>, String> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Component, Prefix};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, GetDriveTypeW};
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Windows};
    let mut parts = dir.components();
    let Some(Component::Prefix(p)) = parts.next() else { return Err(folder_error()) };
    let Prefix::Disk(letter) = p.kind() else { return Err(folder_error()) };
    if !matches!(parts.next(), Some(Component::RootDir)) || parts.clone().count() < 2
        || dir.file_name() != Some(std::ffi::OsStr::new("Pilune"))
        || parts.any(|c| !matches!(c, Component::Normal(s) if !s.to_string_lossy().ends_with(['.', ' ']) && !s.to_string_lossy().contains(':'))) {
        return Err(folder_error());
    }
    let root = HSTRING::from(format!("{}:\\", letter as char));
    // SAFETY: The drive prefix came from a local absolute path.
    if unsafe { GetDriveTypeW(&root) } != windows::Win32::System::WindowsProgramming::DRIVE_FIXED { return Err(folder_error()); }
    let mut held = vec![];
    let mut path = PathBuf::new();
    for part in dir.components() {
        path.push(part);
        if !matches!(part, Component::Normal(_)) { continue; }
        let file = match File::options().access_mode(0x80).share_mode(3)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound && path == dir => break,
            Err(_) => return Err(folder_error()),
        };
        let meta = file.metadata().map_err(|_| folder_error())?;
        if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 { return Err(folder_error()); }
        held.push(file);
    }
    let canonical = |path: &Path| fs::canonicalize(path).map(|p| PathBuf::from(p.to_string_lossy().to_lowercase())).map_err(|_| folder_error());
    let parent = canonical(dir.parent().ok_or_else(folder_error)?)?;
    for id in [FOLDERID_Windows, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86] {
        if parent.starts_with(canonical(&known_folder(&id)?)?) { return Err(folder_error()); }
    }
    if dir.exists() {
        if !registered && fs::read_dir(dir).map_err(|_| folder_error())?.next().is_some() { return Err(folder_error()); }
        for name in [PILUNE_EXE_NAME, CLEAN_EXE_NAME] {
            if let Ok(meta) = fs::symlink_metadata(dir.join(name))
                && (!meta.is_file() || meta.file_attributes() & 0x400 != 0) { return Err(folder_error()); }
        }
    }
    Ok(held)
}

/// The folder of the current installation. A folder that is gone, such as one on a removed drive, does not count.
fn registered_dir(uninstall_key: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(read_reg_sz(uninstall_key, "InstallLocation")?);
    (dir.is_absolute() && dir.ends_with("Pilune") && dir.join(PILUNE_EXE_NAME).is_file()).then_some(dir)
}

/// Checks only a folder the user just chose. The default and current folders may sit behind a redirected profile.
fn hold_new_folder(dir: &Path, default: &Path, uninstall_key: &str) -> Result<Vec<File>, String> {
    if dir == default || registered_dir(uninstall_key).is_some_and(|d| d == dir) { return Ok(Vec::new()); }
    let _parents = check_folder(dir, false)?;
    if !dir.exists() { fs::create_dir(dir).map_err(|_| folder_error())?; }
    check_folder(dir, false)
}

pub fn choose_folder(target: &Target) -> Result<Option<PathBuf>, String> {
    let Some(parent) = crate::sort::pick_folder_dialog(t!("Chọn nơi cài Pilune", "Choose where to install Pilune")) else { return Ok(None) };
    let dir = PathBuf::from(parent).join("Pilune");
    let _held = check_folder(&dir, dir == target.install_dir && is_installed(target))?;
    let probe = if dir.exists() { dir.as_path() } else { dir.parent().ok_or_else(folder_error)? };
    let test = probe.join(format!(".pilune-write-{}", std::process::id()));
    drop(File::create_new(&test).map_err(|_| folder_error())?);
    fs::remove_file(test).map_err(|_| folder_error())?;
    let warning = HSTRING::from(t!("Pilune chạy khi đăng nhập. Chỉ tiếp tục nếu người khác không thể sửa tệp trong thư mục này.",
        "Pilune runs at sign-in. Continue only if other users cannot change files in this folder."));
    // SAFETY: Both strings remain live until this modal confirmation returns.
    let ok = unsafe { MessageBoxW(None, &warning, &HSTRING::from(dir.as_os_str()),
        windows::Win32::UI::WindowsAndMessaging::MB_OKCANCEL | windows::Win32::UI::WindowsAndMessaging::MB_ICONWARNING) };
    Ok((ok == IDOK).then_some(dir))
}

impl Target {
    /// Đích thật trên máy của người dùng hiện tại (`%LOCALAPPDATA%\Programs\Pilune`).
    pub fn real() -> Result<Self, String> {
        let local_root = known_folder(&FOLDERID_LocalAppData)?;
        let roaming_root = known_folder(&FOLDERID_RoamingAppData)?;
        let start_menu_dir = known_folder(&FOLDERID_Programs)?;
        let install_dir = registered_dir(UNINSTALL_KEY).unwrap_or_else(|| local_root.join("Programs").join("Pilune"));
        Ok(Self {
            install_dir,
            start_menu_dir,
            uninstall_key: UNINSTALL_KEY.into(),
            run_key: RUN_KEY.into(),
            startup_task: crate::autostart::task_name(),
            hook_configs: crate::hooks::configured_files(),
            roaming_dir: roaming_root.join("Pilune"),
            local_dir: local_root.join("Pilune"),
            cred_prefix: "Pilune/".into(),
            stop_event: STOP_EVENT.into(),
            guard_lock: GUARD_LOCK.into(),
            worker_lock: WORKER_LOCK.into(),
            restore_taskbar: true,
            launch_after: true,
        })
    }

    /// Bộ cài và trình gỡ chạy riêng, trước khi giao diện chính đọc cấu hình.
    pub fn apply_language(&self) {
        use pilune_core::config;
        let language = fs::read_to_string(self.roaming_dir.join("config.toml"))
            .ok()
            .and_then(|s| config::parse(&s).ok())
            .map(|cfg| cfg.appearance.language)
            .unwrap_or_default();
        pilune_core::lang::select(language, crate::system::languages);
    }

    pub fn exe_path(&self) -> PathBuf {
        self.install_dir.join(PILUNE_EXE_NAME)
    }

    pub fn clean_path(&self) -> PathBuf {
        self.install_dir.join(CLEAN_EXE_NAME)
    }

    pub fn shortcut_path(&self) -> PathBuf {
        self.start_menu_dir.join(SHORTCUT_NAME)
    }
}

/// Kiểm tra máy đã có bản Pilune cài tại `target` chưa.
pub fn is_installed(target: &Target) -> bool {
    target.exe_path().is_file() || reg_key_exists(&target.uninstall_key)
}

// Used only when upgrading from a build that predates the saved version marker.
pub fn previous_version() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = PathBuf::from(read_reg_sz(UNINSTALL_KEY, "InstallLocation")?);
    (exe == dir.join(PILUNE_EXE_NAME)).then(|| read_reg_sz(UNINSTALL_KEY, "PreviousVersion"))?
}

/// Bản đang nằm trên máy, để bộ cài nói rõ cập nhật từ đâu.
pub fn installed_version(target: &Target) -> Option<String> {
    read_reg_sz(&target.uninstall_key, "DisplayVersion")
}

/// Dừng bản Pilune đang chạy bằng đúng cơ chế của `--restore` (sự kiện dừng + chờ khoá canh chừng).
pub fn stop_running(target: &Target, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    let stop_name = HSTRING::from(&target.stop_event);
    // SAFETY: Mở sự kiện dừng cục bộ của phiên canh chừng nếu tồn tại, báo dừng rồi đóng ngay.
    unsafe {
        if let Ok(stop) = OpenEventW(EVENT_MODIFY_STATE, false, &stop_name) {
            let _guard = OwnedHandle(stop);
            let _ = SetEvent(stop);
        }
    }
    let _guard_lock = acquire_mutex(&target.guard_lock, remaining_ms(deadline))?
        .ok_or_else(|| t!("Pilune đang chạy không dừng được trong thời gian chờ.", "Timed out waiting for Pilune to stop").to_string())?;
    let _worker_lock = acquire_mutex(&target.worker_lock, remaining_ms(deadline))?
        .ok_or_else(|| t!("Luồng giữ taskbar không dừng được trong thời gian chờ.", "Timed out waiting for the taskbar guard").to_string())?;
    drop(_worker_lock);
    drop(_guard_lock);

    if target.restore_taskbar && crate::taskbar::restore() != ExitCode::SUCCESS {
        return Err(t!("Không khôi phục được taskbar của Windows.", "Could not restore the Windows taskbar").into());
    }
    Ok(())
}

/// Các chặng người dùng thấy trên cửa sổ cài đặt, theo đúng thứ tự.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Stop,
    Copy,
    Register,
    Open,
}

/// Cài Pilune vào `target`, báo từng chặng qua `step`. Lỗi giữa chừng thì mở lại bản đang có, để người dùng không
/// bị bỏ lại không thanh nào.
pub fn install(target: &Target, bins: Binaries<'_>, opts: InstallOptions, step: &dyn Fn(Step)) -> Result<Vec<String>, String> {
    let done = install_steps(target, bins, opts, step);
    if done.is_err() && target.launch_after && target.exe_path().is_file() {
        let _ = open_pilune(target);
    }
    done
}

fn open_pilune(target: &Target) -> io::Result<()> {
    Command::new(target.exe_path())
        .arg("--guard")
        .current_dir(&target.install_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

fn install_steps(target: &Target, bins: Binaries<'_>, opts: InstallOptions, step: &dyn Fn(Step)) -> Result<Vec<String>, String> {
    if bins.pilune.is_empty() || bins.clean.is_empty() {
        return Err(t!("Bản dựng này chưa nhúng file chạy Pilune.", "This build has no embedded Pilune binaries").into());
    }
    let updating = is_installed(target);
    let old_dir = registered_dir(&target.uninstall_key);
    let _held = if target.restore_taskbar {
        let default = known_folder(&FOLDERID_LocalAppData)?.join("Programs").join("Pilune");
        hold_new_folder(&target.install_dir, &default, &target.uninstall_key)?
    } else { Vec::new() };

    // 1. Dừng Pilune đang chạy ở bất kỳ đâu, chờ tối đa stop_timeout (10 giây).
    step(Step::Stop);
    stop_running(target, opts.stop_timeout)?;

    // 2. Chép hai file chạy vào nơi cài bằng file tạm cạnh đó rồi đổi tên, thử lại khi còn bị giữ.
    step(Step::Copy);
    let exe = target.exe_path();
    replace_pair(target, bins, opts.copy_timeout)
        .map_err(|e| tf!("Không cập nhật được file chương trình: {e}", "Could not update program files: {e}"))?;

    // 3. Tạo lối tắt Start.
    step(Step::Register);
    create_shortcut(&target.shortcut_path(), &exe, &target.install_dir)
        .map_err(|e| tf!("Không tạo được lối tắt Start: {e}", "Could not create Start shortcut: {e}"))?;

    // 4. Ghi khoá Uninstall cho Cài đặt Windows.
    let total_bytes = (bins.pilune.len() + bins.clean.len()) as u64;
    write_uninstall_key(&target.uninstall_key, &target.install_dir, &exe, total_bytes)
        .map_err(|e| tf!("Không ghi được thông tin gỡ cài đặt: {e}", "Could not register uninstaller: {e}"))?;

    // 5. Chạy cùng Windows theo công tắc; cập nhật thì giữ lựa chọn cũ và sửa đường dẫn về nơi cài.
    let want_autostart = match opts.autostart {
        Autostart::Set(on) => Some(on),
        Autostart::KeepOnUpdate(default_on) => {
            if updating {
                crate::autostart::enabled_in(&target.run_key, &target.startup_task).then_some(true)
            } else {
                Some(default_on)
            }
        }
    };
    if let Some(on) = want_autostart {
        crate::autostart::set_in(&target.run_key, &target.startup_task, &exe, on)
            .map_err(|e| tf!("Không đặt được mục Chạy cùng Windows: {e}", "Could not set launch at startup: {e}"))?;
    }

    // 6. Sửa hook đã bật của Claude Code, Codex về đường dẫn cài mới; chưa bật thì bỏ qua.
    let warnings = update_hooks(target, Some(&exe));

    if let Some(old) = old_dir { remove_moved_copy(&old, &target.install_dir); }

    if let Some(code) = opts.language {
        crate::files::save_setup_language(&target.roaming_dir, code)
            .map_err(|e| format!("{}: {e}", t!("Không lưu được cấu hình", "Could not save settings")))?;
    }

    // 7. Mở Pilune sau khi cài.
    if target.launch_after {
        step(Step::Open);
        open_pilune(target)
            .map_err(|e| tf!("Đã cài xong nhưng không mở được Pilune: {e}", "Installed, but could not open Pilune: {e}"))?;
    }

    remove_backups(&target.install_dir);
    Ok(warnings)
}

fn remove_backups(dir: &Path) {
    use std::os::windows::fs::MetadataExt;
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if let Some(digits) = name.to_str().and_then(|s| s.strip_prefix(".pilune-old-"))
            .and_then(|s| s.strip_suffix(".tmp"))
            && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            && let Ok(meta) = entry.metadata()
            && meta.is_file() && meta.file_attributes() & 0x400 == 0
        {
            // A running copy may still have the old image mapped. Retry only on a later install.
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// After a move, takes away the two programs in the old folder and nothing else. A leftover file does no harm.
fn remove_moved_copy(old: &Path, new: &Path) {
    let (Ok(a), Ok(b)) = (fs::canonicalize(old), fs::canonicalize(new)) else { return };
    if a == b { return; }
    for name in [PILUNE_EXE_NAME, CLEAN_EXE_NAME] { let _ = fs::remove_file(old.join(name)); }
    let _ = fs::remove_dir(old);
}

fn update_hooks(target: &Target, exe: Option<&Path>) -> Vec<String> {
    let mut failed = Vec::new();
    for (key, path) in &target.hook_configs {
        let update = || match exe {
            Some(exe) => crate::hooks::relink_file(path, key, exe),
            None => crate::hooks::remove_file(path, key),
        };
        if let Err(e) = update()
            && (e.kind() != io::ErrorKind::WouldBlock || update().is_err())
        {
            failed.push(key.clone());
        }
    }
    failed
}

pub fn hook_warning(tools: &[String]) -> String {
    let names: Vec<_> = tools.iter().map(|t| match t.as_str() {
        "claude" => "Claude Code",
        "codex" => "Codex",
        other => other,
    }).collect();
    tf!("Chưa cập nhật được hook của {}. Hãy kiểm tra cấu hình công cụ.", "Could not update hooks for {}. Check tool settings", names.join(", "))
}

/// Trả về tên các công cụ còn lỗi hook.
pub fn uninstall(target: &Target, opts: UninstallOptions) -> Result<Vec<String>, String> {
    // Hỏi quyền trước khi dừng Pilune: không được duyệt thì mọi thứ còn nguyên.
    if target.restore_taskbar && crate::clean::helper_installed() {
        crate::clean::configure_helper(false, &target.install_dir.join(CLEAN_EXE_NAME))
            .map_err(|_| t!("Cần bạn đồng ý cấp quyền để gỡ trợ thủ quyền quản trị. Hãy thử gỡ lại.", "Allow the administrator prompt to remove the helper, then try again.").to_owned())?;
    }

    // Dừng Pilune và trả taskbar.
    stop_running(target, opts.stop_timeout)?;
    if target.restore_taskbar {
        crate::banners::restore();
        crate::youtube::remove(&target.local_dir);
    }

    // Gỡ hook của các công cụ AI đã nối (lỗi ở file công cụ ngoài không chặn việc gỡ).
    let warnings = update_hooks(target, None);

    crate::autostart::set_in(&target.run_key, &target.startup_task, Path::new(""), false)
        .map_err(|e| tf!("Không gỡ được mục Chạy cùng Windows: {e}", "Could not remove startup entry: {e}"))?;

    if opts.remove_data {
        remove_dir_retry(&target.roaming_dir, Duration::from_secs(2))
            .map_err(|e| tf!("Không xoá được thư mục cấu hình: {e}", "Could not remove settings: {e}"))?;
        remove_dir_retry(&target.local_dir, Duration::from_secs(2))
            .map_err(|e| tf!("Không xoá được thư mục dữ liệu: {e}", "Could not remove data: {e}"))?;
        delete_credentials(&target.cred_prefix)
            .map_err(|e| tf!("Không xoá được khoá trong Credential Manager: {e}", "Could not clear Credential Manager keys: {e}"))?;
    }

    remove_installed_files(target).map_err(|e| tf!("Không hoàn tất được việc gỡ Pilune: {e}", "Could not finish uninstalling Pilune: {e}"))?;
    Ok(warnings)
}

fn regular(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_file()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn remove_installed_files(target: &Target) -> io::Result<()> {
    let clean = target.clean_path();
    if regular(&clean)? && let Err(e) = remove_file_if_exists(&clean) {
        if !is_locked_error(&e) {
            return Err(e);
        }
        schedule_self_delete(&clean, false)?;
    }

    // Khoá Uninstall trỏ vào pilune.exe. Giữ tên riêng để trả lại nếu hai bước cuối lỗi.
    let exe = target.exe_path();
    let running = std::env::current_exe().is_ok_and(|p| p == exe);
    let private = if regular(&exe)? {
        Some(if running { schedule_self_delete(&exe, true)?.0 } else { move_aside(&exe)? })
    } else {
        None
    };
    let finish = remove_file_if_exists(&target.shortcut_path())
        .and_then(|()| delete_reg_tree(&target.uninstall_key));
    if let Some(path) = private {
        if finish.is_err() {
            move_new(&path, &exe)?;
        } else if !running && let Err(e) = remove_file_if_exists(&path) {
            if !is_locked_error(&e) {
                return Err(e);
            }
            delete_later(&path, false)?;
        }
    }
    finish?;
    let install_dir = &target.install_dir;
    match fs::remove_dir(install_dir) {
        Ok(()) => {}
        Err(e)
            if e.kind() == io::ErrorKind::NotFound
                || e.kind() == io::ErrorKind::DirectoryNotEmpty
                || e.raw_os_error() == Some(145) => {}
        Err(e) => return Err(e),
    }
    Ok(())
}

/// Điểm vào cho `pilune.exe --uninstall [--silent]`.
pub fn uninstall_cli(silent: bool) -> ExitCode {
    crate::screens::ensure_dpi_aware();
    let target = match Target::real() {
        Ok(t) => t,
        Err(e) => {
            if !silent {
                show_error(t!("Gỡ Pilune", "Uninstall Pilune"), &e);
            }
            return ExitCode::FAILURE;
        }
    };
    target.apply_language();
    let remove_data = if silent {
        false
    } else {
        match confirm_uninstall() {
            Ok(Confirm { proceed: false, .. }) => return ExitCode::SUCCESS,
            Ok(Confirm { proceed: true, remove_data }) => remove_data,
            Err(e) => {
                show_error(t!("Gỡ Pilune", "Uninstall Pilune"), &e);
                return ExitCode::FAILURE;
            }
        }
    };
    match uninstall(&target, UninstallOptions { remove_data, ..Default::default() }) {
        Ok(warnings) => {
            if !warnings.is_empty() {
                let message = hook_warning(&warnings);
                if silent {
                    eprintln!("{message}");
                } else {
                    let text = HSTRING::from(message);
                    // SAFETY: Hai chuỗi tồn tại đến khi đóng hộp thoại.
                    unsafe { let _ = MessageBoxW(None, &text, t!(w!("Đã gỡ Pilune"), w!("Pilune removed")), MB_OK | MB_TOPMOST | MB_SETFOREGROUND); }
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            if !silent {
                show_error(t!("Gỡ Pilune", "Uninstall Pilune"), &e);
            }
            ExitCode::FAILURE
        }
    }
}

// ---- Hộp thoại TaskDialogIndirect (tự bật ComCtl32 v6 không cần sửa manifest chung) ----

const COMCTL_V6_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0" processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>"#;

#[repr(C)]
struct ActCtxW {
    cb_size: u32,
    dw_flags: u32,
    lp_source: PCWSTR,
    w_processor_architecture: u16,
    w_lang_id: u16,
    lp_assembly_directory: PCWSTR,
    lp_resource_name: PCWSTR,
    lp_application_name: PCWSTR,
    h_module: HMODULE,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateActCtxW(p_act_ctx: *const ActCtxW) -> HANDLE;
    fn ActivateActCtx(h_act_ctx: HANDLE, lp_cookie: *mut usize) -> BOOL;
    fn DeactivateActCtx(dw_flags: u32, ul_cookie: usize) -> BOOL;
    fn ReleaseActCtx(h_act_ctx: HANDLE);
}

type TaskDialogIndirectFn = unsafe extern "system" fn(
    *const TASKDIALOGCONFIG,
    *mut i32,
    *mut i32,
    *mut BOOL,
) -> HRESULT;

struct ComCtlV6 {
    act_ctx: HANDLE,
    cookie: usize,
    dll: HMODULE,
    task_dialog: TaskDialogIndirectFn,
}

impl ComCtlV6 {
    fn load() -> Result<Self, String> {
        let tmp = std::env::temp_dir().join(format!("pilune-cc6-{}.manifest", std::process::id()));
        fs::write(&tmp, COMCTL_V6_MANIFEST).map_err(|e| tf!("Không tạo được manifest tạm: {e}", "Could not create manifest: {e}"))?;
        let source = HSTRING::from(tmp.as_os_str());
        let ctx = ActCtxW {
            cb_size: size_of::<ActCtxW>() as u32,
            dw_flags: 0,
            lp_source: PCWSTR(source.as_ptr()),
            w_processor_architecture: 0,
            w_lang_id: 0,
            lp_assembly_directory: PCWSTR::null(),
            lp_resource_name: PCWSTR::null(),
            lp_application_name: PCWSTR::null(),
            h_module: HMODULE::default(),
        };
        // SAFETY: `ctx` đúng kích thước và `source` còn sống tới khi CreateActCtxW trả về.
        let act_ctx = unsafe { CreateActCtxW(&ctx) };
        let _ = fs::remove_file(&tmp);
        if act_ctx.is_invalid() {
            return Err(t!("Không tạo được activation context cho ComCtl32 v6.", "Could not create ComCtl32 v6 context").into());
        }
        let mut cookie = 0usize;
        // SAFETY: `act_ctx` vừa tạo hợp lệ; sẽ gọi DeactivateActCtx và ReleaseActCtx khi Drop hoặc lỗi.
        let activated = unsafe { ActivateActCtx(act_ctx, &mut cookie) };
        if !activated.as_bool() {
            // SAFETY: Trả `act_ctx` khi không kích hoạt được.
            unsafe { ReleaseActCtx(act_ctx) };
            return Err(t!("Không kích hoạt được ComCtl32 v6.", "Could not load ComCtl32 v6").into());
        }
        // SAFETY: Nạp comctl32.dll trong activation context v6 để lấy đúng bản có TaskDialogIndirect.
        let dll = match unsafe { LoadLibraryW(w!("comctl32.dll")) } {
            Ok(h) => h,
            Err(e) => {
                // SAFETY: Dọn sạch activation context trước khi trả lỗi.
                unsafe {
                    let _ = DeactivateActCtx(0, cookie);
                    ReleaseActCtx(act_ctx);
                }
                return Err(tf!("Không nạp được comctl32.dll v6: {e}", "Could not load comctl32.dll v6: {e}"));
            }
        };
        // SAFETY: Lấy địa chỉ hàm TaskDialogIndirect từ DLL vừa nạp.
        let proc = unsafe { GetProcAddress(dll, s!("TaskDialogIndirect")) };
        let Some(proc) = proc else {
            // SAFETY: Đóng DLL và activation context khi thiếu hàm.
            unsafe {
                let _ = FreeLibrary(dll);
                let _ = DeactivateActCtx(0, cookie);
                ReleaseActCtx(act_ctx);
            }
            return Err(t!("Không tìm thấy TaskDialogIndirect trong comctl32.dll.", "TaskDialogIndirect missing from comctl32.dll").into());
        };
        // SAFETY: Chữ ký hàm `TaskDialogIndirectFn` khớp với Win32 `TaskDialogIndirect` trong `windows` 0.101.
        let task_dialog: TaskDialogIndirectFn = unsafe { std::mem::transmute(proc) };
        Ok(Self { act_ctx, cookie, dll, task_dialog })
    }
}

impl Drop for ComCtlV6 {
    fn drop(&mut self) {
        // SAFETY: Giải phóng đúng thứ tự ngược lại với lúc nạp.
        unsafe {
            let _ = FreeLibrary(self.dll);
            let _ = DeactivateActCtx(0, self.cookie);
            ReleaseActCtx(self.act_ctx);
        }
    }
}

/// Kiểm tra nạp được `TaskDialogIndirect` qua ComCtl32 v6 (dùng cho test không hiện cửa sổ).
pub fn can_load_task_dialog() -> Result<(), String> {
    let _cc = ComCtlV6::load()?;
    Ok(())
}

/// Hỏi người dùng xác nhận gỡ Pilune bằng `TaskDialogIndirect`.
pub fn confirm_uninstall() -> Result<Confirm, String> {
    let cc = ComCtlV6::load()?;
    let title = HSTRING::from(t!("Gỡ Pilune", "Uninstall Pilune"));
    let main = HSTRING::from(t!("Gỡ Pilune?", "Uninstall Pilune?"));
    let content = HSTRING::from(
        t!("Pilune sẽ dừng, trả lại taskbar của Windows và gỡ khỏi Start cùng các công cụ AI đã nối.", "Pilune will stop, restore the Windows taskbar and disconnect from Start and AI tools."),
    );
    let verify = HSTRING::from(t!("Xoá cả cấu hình và khoá đã lưu", "Delete settings and saved keys"));
    let ok_label = HSTRING::from(t!("Gỡ cài đặt", "Uninstall"));
    let cancel_label = HSTRING::from(t!("Thôi", "Cancel"));

    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: IDOK.0,
            pszButtonText: PCWSTR(ok_label.as_ptr()),
        },
        TASKDIALOG_BUTTON {
            nButtonID: IDCANCEL.0,
            pszButtonText: PCWSTR(cancel_label.as_ptr()),
        },
    ];

    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(main.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: IDCANCEL.0,
        pszVerificationText: PCWSTR(verify.as_ptr()),
        ..Default::default()
    };
    let mut pressed = 0i32;
    let mut checked = BOOL(0);
    let hr = crate::files::with_dialog_owner(|owner| {
        config.hwndParent = owner.unwrap_or_default();
        // SAFETY: Cửa sổ chủ, chuỗi và mảng nút sống trọn thời gian hộp thoại đồng bộ.
        unsafe { (cc.task_dialog)(&raw const config, &mut pressed, std::ptr::null_mut(), &mut checked) }
    });
    hr.ok().map_err(|e| tf!("TaskDialogIndirect thất bại: {e}", "TaskDialogIndirect failed: {e}"))?;
    Ok(Confirm {
        proceed: pressed == IDOK.0,
        remove_data: checked.as_bool(),
    })
}

fn show_error(title: &str, message: &str) {
    let t = HSTRING::from(title);
    let m = HSTRING::from(message);
    // SAFETY: Chuỗi UTF-16 kết thúc bằng NUL sống qua lời gọi đồng bộ MessageBoxW.
    unsafe {
        let _ = MessageBoxW(None, &m, &t, MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND);
    }
}

// ---- Tiện ích tự xoá, file, lối tắt, registry và Credential Manager ----

fn move_new(path: &Path, dest: &Path) -> io::Result<()> {
    use windows::Win32::Storage::FileSystem::MoveFileW;
    // SAFETY: Chuỗi sống suốt lời gọi. MoveFileW không ghi đè tên đã có.
    unsafe { MoveFileW(&HSTRING::from(path.as_os_str()), &HSTRING::from(dest.as_os_str())) }
        .map_err(io::Error::from)
}

fn move_aside(path: &Path) -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let pid = std::process::id();
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dest = path.with_file_name(format!(".pilune-delete-{pid}-{n}.exe"));
        match move_new(path, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn schedule_self_delete(path: &Path, running: bool) -> io::Result<(PathBuf, Child)> {
    let private = move_aside(path)?;
    match delete_later(&private, running) {
        Ok(child) => Ok((private, child)),
        Err(e) => {
            move_new(&private, path)?;
            Err(e)
        }
    }
}

fn delete_later(private: &Path, running: bool) -> io::Result<Child> {
    let mut buf = [0u16; 260];
    // SAFETY: Bộ đệm UTF-16 ghi được, API nhận đúng chiều dài.
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(io::Error::last_os_error());
    }
    let shell = PathBuf::from(OsString::from_wide(&buf[..len])).join(r"WindowsPowerShell\v1.0\powershell.exe");
    // File.Delete từ chối thư mục kể cả khi đường dẫn bị thay sau lúc lên lịch.
    let script = concat!(
        "if ($env:PILUNE_WAIT) { Wait-Process -Id $env:PILUNE_WAIT -ErrorAction SilentlyContinue }; ",
        "$deleteError = $null; ",
        "foreach ($delay in 1,2) { Start-Sleep -Seconds $delay; ",
        "try { [IO.File]::Delete($env:PILUNE_DEL_EXE); $deleteError = $null; break } ",
        "catch { $deleteError = $_ } }; ",
        "if ($deleteError) { [Console]::Error.WriteLine($deleteError.ToString()) }; ",
        "try { [IO.Directory]::Delete($env:PILUNE_DEL_DIR) } ",
        "catch { [Console]::Error.WriteLine($_.ToString()) }; ",
        "if ($deleteError) { exit 1 }; exit 0"
    );
    Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("PILUNE_WAIT", if running { std::process::id().to_string() } else { String::new() })
        .env("PILUNE_DEL_EXE", private)
        .env("PILUNE_DEL_DIR", private.parent().unwrap())
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(if cfg!(test) { Stdio::piped() } else { Stdio::null() })
        .spawn()
}

fn known_folder(id: &GUID) -> Result<PathBuf, String> {
    // SAFETY: SHGetKnownFolderPath cấp chuỗi bằng CoTaskMem, sao chép ra PathBuf rồi giải phóng ngay.
    unsafe {
        let ptr = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("SHGetKnownFolderPath: {e}"))?;
        let path = PathBuf::from(OsString::from_wide(ptr.as_wide()));
        CoTaskMemFree(Some(ptr.0.cast()));
        Ok(path)
    }
}

fn is_locked_error(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied
        || matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

fn replace_pair(target: &Target, bins: Binaries<'_>, timeout: Duration) -> io::Result<()> {
    let exe = target.exe_path();
    let clean = target.clean_path();
    let first = stage(&exe, bins.pilune)?;
    let second = match stage(&clean, bins.clean) {
        Ok(path) => path,
        Err(e) => {
            let _ = fs::remove_file(first);
            return Err(e);
        }
    };
    let result = (|| {
        let backup = exe.with_file_name(format!(".pilune-old-{}.tmp", std::process::id()));
        let updating = exe.try_exists()?;
        if updating {
            fs::hard_link(&exe, &backup)?;
        }
        if let Err(e) = replace_retry(&first, &exe, timeout) {
            if updating {
                remove_file_if_exists(&backup)?;
            }
            return Err(e);
        }
        if let Err(e) = replace_retry(&second, &clean, timeout) {
            if updating {
                replace_retry(&backup, &exe, timeout)?;
            } else {
                remove_file_if_exists(&exe)?;
            }
            return Err(e);
        }
        if updating {
            remove_file_if_exists(&backup)?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(first);
    let _ = fs::remove_file(second);
    result
}

fn stage(dest: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("pilune.bin");
    let tmp = dest.with_file_name(format!(".{name}.tmp.{}", std::process::id()));
    let mut file = File::create_new(&tmp)?;
    let wrote = (|| {
        file.write_all(bytes)?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = wrote {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    Ok(tmp)
}

fn replace_retry(tmp: &Path, dest: &Path, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        match fs::rename(tmp, dest) {
            Ok(()) => return Ok(()),
            Err(e) if is_locked_error(&e) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(60));
            }
            Err(e) => return Err(e),
        }
    }
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_dir_retry(dir: &Path, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        match fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) if is_locked_error(&e) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(e),
        }
    }
}

// Không nạp và dỡ ComCtl32 trong lúc test khác dùng ShellLink cùng tiến trình.
#[cfg(test)]
static SHELL_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn create_shortcut(lnk: &Path, exe: &Path, work_dir: &Path) -> windows::core::Result<()> {
    #[cfg(test)]
    let _guard = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent).map_err(windows::core::Error::from)?;
    }
    // SAFETY: Khởi tạo COM trên luồng hiện tại, cân bằng CoUninitialize đúng khi CoInitializeEx thành công.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if hr != RPC_E_CHANGED_MODE {
            hr.ok()?;
        }
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetWorkingDirectory(&HSTRING::from(work_dir.as_os_str()))?;
            link.SetDescription(&HSTRING::from("Pilune"))?;
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(&HSTRING::from(lnk.as_os_str()), true)?;
            Ok(())
        })();
        if hr.is_ok() {
            CoUninitialize();
        }
        result
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: Handle thuộc sở hữu duy nhất của OwnedHandle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct MutexGuard(OwnedHandle);

impl Drop for MutexGuard {
    fn drop(&mut self) {
        // SAFETY: Luồng này đang giữ mutex, nhả trước khi OwnedHandle đóng handle.
        unsafe {
            let _ = ReleaseMutex(self.0.0);
        }
    }
}

fn remaining_ms(deadline: Instant) -> u32 {
    deadline
        .saturating_duration_since(Instant::now())
        .as_millis()
        .min(u128::from(u32::MAX - 1)) as u32
}

fn acquire_mutex(name: &str, timeout_ms: u32) -> Result<Option<MutexGuard>, String> {
    let name = HSTRING::from(name);
    // SAFETY: Tạo hoặc mở mutex đặt tên cục bộ rồi chờ trong giới hạn `timeout_ms`.
    let raw = unsafe { CreateMutexW(None, false, &name) }
        .map_err(|e| format!("CreateMutexW: {e}"))?;
    let handle = OwnedHandle(raw);
    // SAFETY: Handle vừa tạo hợp lệ.
    let wait = unsafe { WaitForSingleObject(handle.0, timeout_ms) };
    match wait {
        WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(MutexGuard(handle))),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(t!("WaitForSingleObject thất bại.", "WaitForSingleObject failed").into()),
    }
}

struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: Handle registry được mở hoặc tạo hợp lệ trong mô-đun này.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn win32_err(err: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(err.0 as i32)
}

fn reg_key_exists(subkey: &str) -> bool {
    let sub = HSTRING::from(subkey);
    let mut raw = HKEY::default();
    // SAFETY: Chỉ mở kiểm tra tồn tại rồi đóng ngay qua RegKey.
    let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &sub, None, KEY_READ, &mut raw) };
    if err == ERROR_SUCCESS {
        let _ = RegKey(raw);
        true
    } else {
        false
    }
}

fn set_reg_sz(key: HKEY, name: &str, value: &str) -> io::Result<()> {
    let name = HSTRING::from(name);
    let data: Vec<u8> = value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: `key` mở hợp lệ với KEY_SET_VALUE và `data` là chuỗi UTF-16LE kết thúc bằng NUL.
    let err = unsafe { RegSetValueExW(key, &name, None, REG_SZ, Some(&data)) };
    if err == ERROR_SUCCESS { Ok(()) } else { Err(win32_err(err)) }
}

fn read_reg_sz(subkey: &str, name: &str) -> Option<String> {
    let sub = HSTRING::from(subkey);
    let val = HSTRING::from(name);
    let mut size = 0u32;
    // SAFETY: Truy vấn độ dài chuỗi REG_SZ, chuỗi tên sống suốt lời gọi.
    let err = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &sub, &val, RRF_RT_REG_SZ, None, None, Some(&mut size))
    };
    if err != ERROR_SUCCESS || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: Bộ đệm có đủ dung lượng `bytes`.
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &sub,
            &val,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if err != ERROR_SUCCESS {
        return None;
    }
    let n = (bytes as usize / 2).min(buf.len());
    let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn set_reg_dword(key: HKEY, name: &str, value: u32) -> io::Result<()> {
    let name = HSTRING::from(name);
    let data = value.to_le_bytes();
    // SAFETY: `key` mở hợp lệ với KEY_SET_VALUE và `data` là 4 byte little-endian cho REG_DWORD.
    let err = unsafe { RegSetValueExW(key, &name, None, REG_DWORD, Some(&data)) };
    if err == ERROR_SUCCESS { Ok(()) } else { Err(win32_err(err)) }
}

fn write_uninstall_key(
    subkey: &str,
    install_dir: &Path,
    exe: &Path,
    total_bytes: u64,
) -> io::Result<()> {
    let sub = HSTRING::from(subkey);
    let mut raw = HKEY::default();
    // SAFETY: Tạo hoặc mở khoá Uninstall trong HKCU với quyền ghi giá trị.
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &sub,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut raw,
            None,
        )
    };
    if err != ERROR_SUCCESS {
        return Err(win32_err(err));
    }
    let key = RegKey(raw);
    let exe_str = exe.display().to_string();
    let dir_str = install_dir.display().to_string();
    let kb = total_bytes.div_ceil(1024).max(1).min(u64::from(u32::MAX)) as u32;

    set_reg_sz(key.0, "DisplayName", "Pilune")?;
    let previous = read_reg_sz(subkey, "DisplayVersion").unwrap_or_default();
    set_reg_sz(key.0, "PreviousVersion", &previous)?;
    set_reg_sz(key.0, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    set_reg_sz(key.0, "Publisher", "Pilune")?;
    set_reg_sz(key.0, "DisplayIcon", &format!("{exe_str},0"))?;
    set_reg_sz(key.0, "InstallLocation", &dir_str)?;
    set_reg_sz(key.0, "UninstallString", &format!("\"{exe_str}\" --uninstall"))?;
    set_reg_sz(key.0, "QuietUninstallString", &format!("\"{exe_str}\" --uninstall --silent"))?;
    set_reg_dword(key.0, "EstimatedSize", kb)?;
    set_reg_dword(key.0, "NoModify", 1)?;
    set_reg_dword(key.0, "NoRepair", 1)?;
    Ok(())
}

fn delete_reg_tree(subkey: &str) -> io::Result<()> {
    let sub = HSTRING::from(subkey);
    // SAFETY: Xoá khoá Uninstall trong HKCU theo đường dẫn đã truyền vào.
    let err = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &sub) };
    if err == ERROR_SUCCESS || err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        Err(win32_err(err))
    }
}

fn delete_credentials(prefix: &str) -> windows::core::Result<()> {
    let filter = HSTRING::from(format!("{prefix}*"));
    let mut count = 0u32;
    let mut creds: *mut *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: CredEnumerateW cấp mảng con trỏ CREDENTIALW; sao chép tên ra xong gọi CredFree ngay.
    let found: Vec<(String, CRED_TYPE)> = unsafe {
        match CredEnumerateW(&filter, None, &mut count, &mut creds) {
            Ok(()) => {
                let slice = std::slice::from_raw_parts(creds, count as usize);
                let mut list = Vec::with_capacity(slice.len());
                for &cred_ptr in slice {
                    if cred_ptr.is_null() {
                        continue;
                    }
                    let cred = &*cred_ptr;
                    if let Ok(name) = cred.TargetName.to_string()
                        && name.starts_with(prefix)
                    {
                        list.push((name, cred.Type));
                    }
                }
                CredFree(creds.cast());
                list
            }
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Vec::new(),
            Err(e) => return Err(e),
        }
    };
    for (name, cred_type) in found {
        let target = HSTRING::from(name);
        // SAFETY: `target` kết thúc bằng NUL và sống qua lời gọi CredDeleteW.
        match unsafe { CredDeleteW(&target, cred_type, None) } {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CredReadW, CredWriteW,
    };
    use windows::Win32::System::Com::STGM_READ;
    use windows::Win32::System::Registry::{RRF_RT_REG_DWORD, RegDeleteKeyW};
    use windows::Win32::System::Threading::CreateEventW;
    use windows::Win32::UI::Shell::SLGP_RAWPATH;
    use windows::core::PWSTR;

    fn install(target: &Target, bins: Binaries<'_>, opts: InstallOptions) -> Result<Vec<String>, String> {
        let steps = std::cell::RefCell::new(vec![]);
        let done = super::install(target, bins, opts, &|s| steps.borrow_mut().push(s));
        if done.is_ok() {
            assert_eq!(*steps.borrow(), [Step::Stop, Step::Copy, Step::Register]);
            assert_eq!(installed_version(target).as_deref(), Some(env!("CARGO_PKG_VERSION")));
        }
        done
    }

    struct Sandbox {
        root: PathBuf,
        reg_root: String,
        target: Target,
    }

    impl Sandbox {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let pid = std::process::id();
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("pilune-install-test-{pid}-{id}-{tag}"));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();

            let reg_root = format!("Software\\Pilune-thu-{pid}\\case-{id}-{tag}");
            let target = Target {
                install_dir: root.join("Programs").join("Pilune"),
                start_menu_dir: root.join("StartMenu"),
                uninstall_key: format!("{reg_root}\\Uninstall\\Pilune"),
                run_key: format!("{reg_root}\\Run"),
                startup_task: String::new(),
                hook_configs: vec![
                    ("claude".into(), root.join("claude").join("settings.json")),
                    ("codex".into(), root.join("codex").join("hooks.json")),
                ],
                roaming_dir: root.join("Roaming").join("Pilune"),
                local_dir: root.join("Local").join("Pilune"),
                cred_prefix: format!("Pilune-thu-{pid}-{id}/"),
                stop_event: format!("Local\\Pilune-thu-{pid}-{id}.Stop"),
                guard_lock: format!("Local\\Pilune-thu-{pid}-{id}.Lock"),
                worker_lock: format!("Local\\Pilune-thu-{pid}-{id}.Worker"),
                restore_taskbar: false,
                launch_after: false,
            };
            Self { root, reg_root, target }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let pid = std::process::id();
            let top = HSTRING::from(format!("Software\\Pilune-thu-{pid}"));
            let sub = HSTRING::from(&self.reg_root);
            // SAFETY: Chỉ xoá nhánh riêng của test này, rồi xoá khoá cha không đệ quy khi test cuối xong.
            unsafe {
                let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &sub);
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &top);
            }
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn removes_only_obsolete_program_backups() {
        let sb = Sandbox::new("backups");
        let dir = &sb.target.install_dir;
        fs::create_dir_all(dir).unwrap();
        let keep = ["pilune.exe", "pilune-clean.exe", ".pilune-old-.tmp", ".pilune-old-2.tmp.more",
            ".pilune-old-2x.tmp", ".pilune-old-١.tmp", ".Pilune-old-3.tmp", ".pilune-old-4.TMP"];
        for name in keep { fs::write(dir.join(name), b"keep").unwrap(); }
        let sub = dir.join(".pilune-old-9.tmp");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join(".pilune-old-12.tmp"), b"keep").unwrap();
        let locked = dir.join(".pilune-old-0001.tmp");
        fs::write(&locked, b"locked").unwrap();
        let guard = OpenOptions::new().read(true).share_mode(0).open(&locked).unwrap();
        let old = dir.join(".pilune-old-123456789012345678901.tmp");
        fs::write(&old, b"old").unwrap();
        remove_backups(dir);
        assert!(!old.exists());
        assert!(locked.exists());
        drop(guard);
        remove_backups(dir);
        assert!(!locked.exists());
        for name in keep { assert_eq!(fs::read(dir.join(name)).unwrap(), b"keep"); }
        assert!(sub.join(".pilune-old-12.tmp").is_file());
    }

    #[test]
    fn custom_target_refuses_unrelated_contents_and_drive_roots() {
        let sb = Sandbox::new("custom");
        let dir = sb.root.join("Pilune");
        assert!(check_folder(&dir, false).is_ok());
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("unrelated.txt"), b"keep").unwrap();
        assert!(check_folder(&dir, false).is_err());
        assert!(check_folder(Path::new(r"C:\Pilune"), false).is_err());
        assert!(check_folder(Path::new(r"\\server\share\Pilune"), false).is_err());
        assert_eq!(fs::read(dir.join("unrelated.txt")).unwrap(), b"keep");
    }

    #[test]
    fn redirected_or_missing_folders_do_not_block_updates() {
        let sb = Sandbox::new("redirected");
        let key = &sb.target.uninstall_key;
        fs::create_dir(sb.root.join("Real")).unwrap();
        let link = sb.root.join("Link");
        let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(sb.root.join("Real")).creation_flags(CREATE_NO_WINDOW.0).output().unwrap();
        assert!(made.status.success());
        let dir = link.join("Pilune");
        let elsewhere = sb.root.join("Default").join("Pilune");
        assert!(hold_new_folder(&dir, &elsewhere, key).is_err(), "a new choice behind a junction is refused");
        assert!(hold_new_folder(&dir, &dir, key).is_ok(), "the default folder may be redirected");

        fs::create_dir(&dir).unwrap();
        let exe = dir.join(PILUNE_EXE_NAME);
        fs::write(&exe, b"old").unwrap();
        write_uninstall_key(key, &dir, &exe, 1).unwrap();
        assert_eq!(registered_dir(key).as_deref(), Some(dir.as_path()));
        assert!(hold_new_folder(&dir, &elsewhere, key).is_ok(), "the current folder keeps updating");

        fs::remove_file(&exe).unwrap();
        assert_eq!(registered_dir(key), None, "a folder without Pilune falls back to the default");
        fs::remove_dir(&link).unwrap();
    }

    fn read_reg_dword(subkey: &str, name: &str) -> Option<u32> {
        let sub = HSTRING::from(subkey);
        let val = HSTRING::from(name);
        let mut data = 0u32;
        let mut bytes = size_of::<u32>() as u32;
        // SAFETY: Đọc một REG_DWORD vào biến stack `data`.
        let err = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &sub,
                &val,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut data).cast()),
                Some(&mut bytes),
            )
        };
        (err == ERROR_SUCCESS).then_some(data)
    }

    fn read_lnk_target(lnk: &Path) -> PathBuf {
        let _guard = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Khởi tạo COM trên luồng test, mở .lnk chỉ đọc qua IPersistFile và đọc đường dẫn bằng IShellLinkW.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let pf: IPersistFile = link.cast().unwrap();
            pf.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).unwrap();
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).unwrap();
            drop(pf);
            drop(link);
            if hr.is_ok() {
                CoUninitialize();
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            PathBuf::from(OsString::from_wide(&buf[..end]))
        }
    }

    fn write_cred(target: &str, secret: &str) {
        let name = HSTRING::from(target);
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_ptr().cast_mut()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: Các con trỏ trong `cred` sống tới hết lời gọi.
        unsafe { CredWriteW(&cred, 0).unwrap() };
    }

    fn has_cred(target: &str) -> bool {
        let name = HSTRING::from(target);
        let mut ptr = std::ptr::null_mut();
        // SAFETY: Đọc và trả ngay vùng nhớ bằng CredFree.
        unsafe {
            if CredReadW(&name, CRED_TYPE_GENERIC, None, &mut ptr).is_ok() {
                CredFree(ptr.cast());
                true
            } else {
                false
            }
        }
    }

    fn delete_cred(target: &str) {
        let name = HSTRING::from(target);
        // SAFETY: Chuỗi hợp lệ, bỏ qua nếu không tồn tại.
        unsafe {
            let _ = CredDeleteW(&name, CRED_TYPE_GENERIC, None);
        }
    }

    #[test]
    fn fresh_install_sets_files_shortcut_uninstall_autostart_and_hooks() {
        let sb = Sandbox::new("fresh");
        // Claude đã bật hook trỏ chỗ cũ; Codex chưa có file hook.
        let claude_path = &sb.target.hook_configs[0].1;
        fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
        let old_hook = r#"{"hooks":{"Stop":[{"hooks":[{"args":["--hook","claude"],"command":"C:\\cu\\pilune.exe","type":"command"}]}]}}"#;
        fs::write(claude_path, old_hook).unwrap();

        assert!(!is_installed(&sb.target));
        let bins = Binaries { pilune: b"pilune-v1-bin", clean: b"clean-v1-bin" };
        install(&sb.target, bins, InstallOptions::default()).unwrap();

        assert!(is_installed(&sb.target));
        let exe = sb.target.install_dir.join("pilune.exe");
        let clean = sb.target.install_dir.join("pilune-clean.exe");
        assert_eq!(fs::read(&exe).unwrap(), bins.pilune);
        assert_eq!(fs::read(&clean).unwrap(), bins.clean);

        let lnk = sb.target.start_menu_dir.join("Pilune.lnk");
        assert!(lnk.is_file());
        // Shell có thể mở rộng tên ngắn 8.3 trong thư mục tạm.
        assert_eq!(read_lnk_target(&lnk).canonicalize().unwrap(), exe.canonicalize().unwrap());

        assert_eq!(read_reg_sz(&sb.target.uninstall_key, "DisplayName").as_deref(), Some("Pilune"));
        assert_eq!(
            read_reg_sz(&sb.target.uninstall_key, "DisplayVersion").as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(read_reg_sz(&sb.target.uninstall_key, "Publisher").as_deref(), Some("Pilune"));
        assert_eq!(
            read_reg_sz(&sb.target.uninstall_key, "DisplayIcon").as_deref(),
            Some(format!("{},0", exe.display()).as_str())
        );
        assert_eq!(
            read_reg_sz(&sb.target.uninstall_key, "InstallLocation").as_deref(),
            Some(sb.target.install_dir.display().to_string().as_str())
        );
        assert_eq!(
            read_reg_sz(&sb.target.uninstall_key, "UninstallString").as_deref(),
            Some(format!("\"{}\" --uninstall", exe.display()).as_str())
        );
        assert_eq!(
            read_reg_sz(&sb.target.uninstall_key, "QuietUninstallString").as_deref(),
            Some(format!("\"{}\" --uninstall --silent", exe.display()).as_str())
        );
        assert!(read_reg_dword(&sb.target.uninstall_key, "EstimatedSize").unwrap() >= 1);
        assert_eq!(read_reg_dword(&sb.target.uninstall_key, "NoModify"), Some(1));
        assert_eq!(read_reg_dword(&sb.target.uninstall_key, "NoRepair"), Some(1));

        let run_val = read_reg_sz(&sb.target.run_key, "Pilune").unwrap();
        assert_eq!(run_val, format!("\"{}\" --guard", exe.display()));

        let claude_after = fs::read_to_string(claude_path).unwrap();
        assert!(!claude_after.contains(r"C:\\cu\\pilune.exe"));
        assert!(claude_after.contains("pilune.exe"));
        // Codex chưa bật thì không tự tạo file.
        assert!(!sb.target.hook_configs[1].1.exists());
    }

    #[test]
    fn update_overwrites_old_install_and_keeps_autostart_choice() {
        let sb = Sandbox::new("update");
        let v1 = Binaries { pilune: b"v1", clean: b"c1" };
        // Lần đầu tắt chạy cùng Windows.
        install(
            &sb.target,
            v1,
            InstallOptions { autostart: Autostart::Set(false), ..Default::default() },
        )
        .unwrap();
        assert_eq!(read_reg_sz(&sb.target.run_key, "Pilune"), None);

        // Cập nhật với KeepOnUpdate(true): phải giữ nguyên trạng thái tắt.
        let v2 = Binaries { pilune: b"v2-new", clean: b"c2-new" };
        install(&sb.target, v2, InstallOptions::default()).unwrap();
        assert_eq!(fs::read(sb.target.install_dir.join("pilune.exe")).unwrap(), b"v2-new");
        assert_eq!(fs::read(sb.target.install_dir.join("pilune-clean.exe")).unwrap(), b"c2-new");
        assert_eq!(read_reg_sz(&sb.target.run_key, "Pilune"), None);

        // Nếu trước đó đang bật và trỏ sang chỗ cũ, cập nhật phải sửa về nơi cài.
        crate::autostart::set_at(&sb.target.run_key, Path::new(r"C:\cu\pilune.exe"), true).unwrap();
        let v3 = Binaries { pilune: b"v3", clean: b"c3" };
        install(&sb.target, v3, InstallOptions { language: Some("en"), ..Default::default() }).unwrap();
        assert_eq!(fs::read_to_string(sb.target.roaming_dir.join("setup-language")).unwrap(), "en");
        let exe = sb.target.install_dir.join("pilune.exe");
        assert_eq!(
            read_reg_sz(&sb.target.run_key, "Pilune").as_deref(),
            Some(format!("\"{}\" --guard", exe.display()).as_str())
        );
    }

    #[test]
    fn moving_the_install_removes_only_the_old_programs() {
        let mut sb = Sandbox::new("move");
        install(&sb.target, Binaries { pilune: b"v1", clean: b"c1" }, InstallOptions::default()).unwrap();
        let old = sb.target.install_dir.clone();
        fs::write(old.join("mine.txt"), b"keep").unwrap();

        // The same folder in another spelling is not a move.
        sb.target.install_dir = sb.root.join("PROGRAMS").join("Pilune");
        install(&sb.target, Binaries { pilune: b"v2", clean: b"c2" }, InstallOptions::default()).unwrap();
        assert_eq!(fs::read(old.join(PILUNE_EXE_NAME)).unwrap(), b"v2");

        sb.target.install_dir = sb.root.join("Other").join("Pilune");
        install(&sb.target, Binaries { pilune: b"v3", clean: b"c3" }, InstallOptions::default()).unwrap();
        assert_eq!(fs::read(sb.target.exe_path()).unwrap(), b"v3");
        assert_eq!(registered_dir(&sb.target.uninstall_key).as_deref(), Some(sb.target.install_dir.as_path()));
        assert_eq!(fs::read_dir(&old).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>(), ["mine.txt"]);
    }

    #[test]
    fn install_retries_when_target_file_is_held_and_cleans_tmp_on_timeout() {
        let sb = Sandbox::new("locked");
        fs::create_dir_all(&sb.target.install_dir).unwrap();
        let exe = sb.target.install_dir.join("pilune.exe");
        fs::write(&exe, b"old").unwrap();

        // Giữ độc quyền file trong 250 ms rồi nhả.
        let held = OpenOptions::new().read(true).write(true).share_mode(0).open(&exe).unwrap();
        let dropper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            drop(held);
        });
        install(
            &sb.target,
            Binaries { pilune: b"new-after-wait", clean: b"clean" },
            InstallOptions { copy_timeout: Duration::from_secs(3), ..Default::default() },
        )
        .unwrap();
        dropper.join().unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new-after-wait");

        // Giữ quá hạn -> báo lỗi và không bỏ lại file .tmp.
        let _still_held = OpenOptions::new().read(true).write(true).share_mode(0).open(&exe).unwrap();
        let err = install(
            &sb.target,
            Binaries { pilune: b"fail", clean: b"clean" },
            InstallOptions { copy_timeout: Duration::from_millis(200), ..Default::default() },
        )
        .unwrap_err();
        assert!(!err.is_empty());
        let left_tmp = fs::read_dir(&sb.target.install_dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".tmp"));
        assert!(!left_tmp, "không được bỏ lại file tạm sau khi lỗi");
    }

    #[test]
    fn stop_running_signals_event_and_waits_for_locks() {
        let sb = Sandbox::new("stop");
        let stop_name = HSTRING::from(&sb.target.stop_event);
        let lock_name = HSTRING::from(&sb.target.guard_lock);
        let worker_name = HSTRING::from(&sb.target.worker_lock);

        let (ready_tx, ready_rx) = mpsc::channel();
        let t = thread::spawn(move || {
            // SAFETY: Tạo event và mutex tạm trong phiên cục bộ cho test, nhả khi nhận tín hiệu dừng.
            unsafe {
                let stop = CreateEventW(None, true, false, &stop_name).unwrap();
                let lock = CreateMutexW(None, true, &lock_name).unwrap();
                let worker = CreateMutexW(None, true, &worker_name).unwrap();
                ready_tx.send(()).unwrap();
                assert_eq!(WaitForSingleObject(stop, 3000), WAIT_OBJECT_0);
                let _ = ReleaseMutex(worker);
                let _ = ReleaseMutex(lock);
                let _ = CloseHandle(worker);
                let _ = CloseHandle(lock);
                let _ = CloseHandle(stop);
            }
        });
        ready_rx.recv().unwrap();
        stop_running(&sb.target, Duration::from_secs(3)).unwrap();
        t.join().unwrap();
    }

    #[test]
    fn uninstall_preserves_foreign_files_and_optional_user_data() {
        let _alone = crate::secrets::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let sb = Sandbox::new("uninstall-keep");
        install(&sb.target, Binaries { pilune: b"p", clean: b"c" }, InstallOptions::default()).unwrap();

        // Tạo hook, cấu hình, dữ liệu, khoá và một file lạ nằm trong thư mục cài.
        let codex_path = &sb.target.hook_configs[1].1;
        fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
        let codex_orig = r#"{"other":1}"#;
        fs::write(codex_path, codex_orig).unwrap();
        crate::hooks::relink_or_enable_for_test(codex_path, "codex", &sb.target.install_dir.join("pilune.exe"));

        fs::create_dir_all(&sb.target.roaming_dir).unwrap();
        fs::write(sb.target.roaming_dir.join("config.toml"), "# giu").unwrap();
        fs::create_dir_all(&sb.target.local_dir).unwrap();
        fs::write(sb.target.local_dir.join("state.json"), "{}").unwrap();
        let foreign = sb.target.install_dir.join("unknown-file.txt");
        fs::write(&foreign, b"khong duoc xoa").unwrap();
        let cred = format!("{}calendar/work", sb.target.cred_prefix);
        write_cred(&cred, "secret");

        uninstall(&sb.target, UninstallOptions { remove_data: false, ..Default::default() }).unwrap();

        assert!(!sb.target.install_dir.join("pilune.exe").exists());
        assert!(!sb.target.install_dir.join("pilune-clean.exe").exists());
        // File lạ và thư mục chứa nó phải còn nguyên.
        assert_eq!(fs::read(&foreign).unwrap(), b"khong duoc xoa");
        assert!(!sb.target.start_menu_dir.join("Pilune.lnk").exists());
        assert_eq!(read_reg_sz(&sb.target.run_key, "Pilune"), None);
        assert_eq!(read_reg_sz(&sb.target.uninstall_key, "DisplayName"), None);
        assert_eq!(fs::read_to_string(codex_path).unwrap(), codex_orig);
        // Chưa đánh dấu xoá cấu hình -> mọi dữ liệu người dùng còn nguyên.
        assert!(sb.target.roaming_dir.join("config.toml").exists());
        assert!(sb.target.local_dir.join("state.json").exists());
        assert!(has_cred(&cred));
        delete_cred(&cred);
    }

    #[test]
    fn uninstall_with_remove_data_cleans_empty_dir_appdata_and_credentials() {
        let _alone = crate::secrets::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let sb = Sandbox::new("uninstall-wipe");
        install(&sb.target, Binaries { pilune: b"p", clean: b"c" }, InstallOptions::default()).unwrap();
        fs::create_dir_all(&sb.target.roaming_dir).unwrap();
        fs::write(sb.target.roaming_dir.join("config.toml"), "x").unwrap();
        fs::create_dir_all(&sb.target.local_dir).unwrap();
        fs::write(sb.target.local_dir.join("state.json"), "{}").unwrap();

        let cred1 = format!("{}stripe/key", sb.target.cred_prefix);
        let cred2 = format!("{}calendar/home", sb.target.cred_prefix);
        let other = format!("Khac-thu-{}/keep", std::process::id());
        write_cred(&cred1, "a");
        write_cred(&cred2, "b");
        write_cred(&other, "c");

        uninstall(&sb.target, UninstallOptions { remove_data: true, ..Default::default() }).unwrap();

        assert!(!sb.target.install_dir.exists(), "thư mục cài trống phải được xoá");
        assert!(!sb.target.roaming_dir.exists());
        assert!(!sb.target.local_dir.exists());
        assert!(!has_cred(&cred1));
        assert!(!has_cred(&cred2));
        assert!(has_cred(&other), "không được xoá mục không thuộc Pilune");
        delete_cred(&other);
    }

    #[test]
    fn self_delete_helper_removes_only_pilune_files_and_keeps_foreign_files() {
        fn diagnostics(dir: &Path, helpers: [(PathBuf, Child); 2]) -> String {
            let remaining = fs::read_dir(dir)
                .and_then(|entries| entries.map(|entry| entry.map(|e| e.file_name())).collect::<io::Result<Vec<_>>>());
            let mut report = format!("remaining files: {remaining:?}");
            for (path, mut child) in helpers {
                let state = match child.try_wait() {
                    Ok(Some(_)) => match child.wait_with_output() {
                        Ok(output) => format!("status: {}, stderr: {}", output.status, String::from_utf8_lossy(&output.stderr)),
                        Err(err) => format!("could not read helper output: {err}"),
                    },
                    Ok(None) => format!("still running (PID {})", child.id()),
                    Err(err) => format!("could not query helper status: {err}"),
                };
                report.push_str(&format!("\n{:?}: {state}", path.file_name()));
            }
            report
        }

        let sb = Sandbox::new("selfdel");
        // Đường dẫn có dấu cách, tiếng Việt có dấu và ký tự đặc biệt của cmd.
        let special = sb.root.join("Thư mục & thử (1)").join("Pilune");
        fs::create_dir_all(&special).unwrap();
        fs::write(special.join("pilune.exe"), b"p").unwrap();
        fs::write(special.join("pilune-clean.exe"), b"c").unwrap();
        let keep = special.join("keep.txt");
        fs::write(&keep, b"ok").unwrap();

        let helpers = [
            schedule_self_delete(&special.join(PILUNE_EXE_NAME), false).unwrap(),
            schedule_self_delete(&special.join(CLEAN_EXE_NAME), false).unwrap(),
        ];
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline
            && fs::read_dir(&special).unwrap().count() > 1
        {
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(fs::read_dir(&special).unwrap().count(), 1, "{}", diagnostics(&special, helpers));
        assert!(!special.join("pilune-clean.exe").exists());
        assert_eq!(fs::read(&keep).unwrap(), b"ok", "file lạ phải còn nguyên");

        // Khi không còn file lạ thì tự xoá cả thư mục rỗng.
        let empty_case = sb.root.join("Trong & (2)").join("Pilune");
        fs::create_dir_all(&empty_case).unwrap();
        fs::write(empty_case.join("pilune.exe"), b"p").unwrap();
        fs::write(empty_case.join("pilune-clean.exe"), b"c").unwrap();
        let helpers = [
            schedule_self_delete(&empty_case.join(PILUNE_EXE_NAME), false).unwrap(),
            schedule_self_delete(&empty_case.join(CLEAN_EXE_NAME), false).unwrap(),
        ];
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline && empty_case.exists() {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(!empty_case.exists(), "thư mục rỗng phải được xoá\n{}", diagnostics(&empty_case, helpers));
    }

    #[test]
    fn task_dialog_v6_symbol_loads_cleanly() {
        let _guard = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        can_load_task_dialog().unwrap();
    }

    #[test]
    fn directory_named_like_binary_is_untouched() {
        let sb = Sandbox::new("directory");
        let dir = sb.target.clean_path();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("keep"), b"ok").unwrap();
        remove_installed_files(&sb.target).unwrap();
        assert!(dir.join("keep").exists());
    }

    #[test]
    fn reinstall_survives_pending_delete() {
        let sb = Sandbox::new("again");
        let t = &sb.target;
        fs::create_dir_all(&t.install_dir).unwrap();
        fs::write(t.exe_path(), b"old").unwrap();
        let (private, _) = schedule_self_delete(&t.exe_path(), false).unwrap();
        assert_ne!(private, t.exe_path());
        fs::write(t.exe_path(), b"new").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while private.try_exists().unwrap() {
            assert!(Instant::now() < deadline, "bản cũ chưa bị xoá");
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(fs::read(t.exe_path()).unwrap(), b"new");
        assert_eq!(fs::read_dir(&t.install_dir).unwrap().count(), 1);
    }

    #[test]
    fn retry_after_data_failure() {
        let _alone = crate::secrets::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let sb = Sandbox::new("data");
        let t = &sb.target;
        install(t, Binaries { pilune: b"p", clean: b"c" }, Default::default()).unwrap();
        fs::create_dir_all(&t.roaming_dir).unwrap();
        let held = OpenOptions::new().write(true).create_new(true).share_mode(0).open(t.roaming_dir.join("locked")).unwrap();
        let opts = UninstallOptions { remove_data: true, ..Default::default() };
        assert!(uninstall(t, opts).is_err());
        assert!(reg_key_exists(&t.uninstall_key) && t.shortcut_path().exists() && t.exe_path().exists());
        drop(held);
        uninstall(t, opts).unwrap();
        assert!(!reg_key_exists(&t.uninstall_key));
    }

    #[test]
    fn helper_rejects_a_directory_at_the_private_name() {
        let sb = Sandbox::new("private");
        let path = sb.root.join(".pilune-delete-1-1.exe");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), b"ok").unwrap();
        let output = delete_later(&path, false).unwrap().wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("Delete"));
        assert_eq!(fs::read(path.join("keep")).unwrap(), b"ok");
    }

    #[test]
    fn retry_after_shortcut_failure() {
        let sb = Sandbox::new("shortcut");
        let t = &sb.target;
        install(t, Binaries { pilune: b"p", clean: b"c" }, Default::default()).unwrap();
        let held = OpenOptions::new().read(true).share_mode(0).open(t.shortcut_path()).unwrap();
        assert!(uninstall(t, Default::default()).is_err());
        assert!(reg_key_exists(&t.uninstall_key) && t.exe_path().is_file());
        drop(held);
        uninstall(t, Default::default()).unwrap();
        assert!(!reg_key_exists(&t.uninstall_key));
    }

    #[test]
    fn locked_second_binary_rolls_back_first() {
        let sb = Sandbox::new("rollback");
        let t = &sb.target;
        install(t, Binaries { pilune: b"old", clean: b"c" }, Default::default()).unwrap();
        let _held = OpenOptions::new().read(true).share_mode(0).open(t.clean_path()).unwrap();
        let opts = InstallOptions { copy_timeout: Duration::ZERO, ..Default::default() };
        assert!(install(t, Binaries { pilune: b"new", clean: b"d" }, opts).is_err());
        assert_eq!(fs::read(t.exe_path()).unwrap(), b"old");
        assert_eq!(fs::read_dir(&t.install_dir).unwrap().count(), 2);
    }

    #[test]
    fn hook_errors_are_warnings() {
        let sb = Sandbox::new("hooks");
        let t = &sb.target;
        let path = &t.hook_configs[1].1;
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{").unwrap();
        let warnings = install(t, Binaries { pilune: b"p", clean: b"c" }, Default::default()).unwrap();
        let removed = uninstall(t, Default::default()).unwrap();
        assert_eq!(warnings, ["codex"]);
        assert_eq!(removed, ["codex"]);
    }
}
