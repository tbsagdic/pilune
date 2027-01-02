//! Chụp màn hình, nhận chữ (OCR) và lưu lịch sử 20 ảnh gần nhất.

pub mod capture;
pub mod image;
pub mod naming;
pub mod ocr;
pub mod qr;
pub mod record;
pub mod store;

pub use capture::{Backend, CapturedScreen, ExcludeGuard, capture_all, capture_window_wgc, process_memory_bytes, visible_windows};
pub use qr::QrHit;

/// False when Windows was told not to open its own tool with Print Screen. Another capture tool has the key then.
pub fn print_screen_free() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let (mut on, mut size) = (1u32, 4u32);
    // SAFETY: Reads four bytes into a live number. It stays 1 when the value is missing.
    let _ = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\Keyboard"), w!("PrintScreenKeyForSnippingEnabled"), RRF_RT_REG_DWORD,
            None, Some((&raw mut on).cast()), Some(&mut size))
    };
    on != 0
}
pub use ocr::{OcrError, OcrLine, OcrOut, OcrWord, available_languages, count_words, recognize};
pub use store::{
    ClipboardImage, HISTORY_LIMIT, build_clipboard_image, copy_image_to_clipboard, decode_png, encode_png,
    list_history, load_png_file, local_stamp_now, resolve_save_dir, save_history, save_unique_png,
};
