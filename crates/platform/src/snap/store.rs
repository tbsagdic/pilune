//! Mã hoá/giải mã PNG (WIC), tạo dữ liệu clipboard ảnh, lưu vào `Ảnh\Pilune` tên không trùng
//! và giữ đúng 20 ảnh gần nhất trong `%LOCALAPPDATA%\Pilune\chup\`.

use pilune_core::t;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pilune_core::data::{Bitmap, Pic, Unix};
use pilune_core::snap::HistoryItem;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmapEncoder, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STATFLAG_NONAME, STATSTG,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_DIB;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Videos, KF_FLAG_DEFAULT, SHCreateMemStream, SHGetKnownFolderPath};
use windows::core::w;

use crate::icons::ComGuard;

/// Số ảnh tối đa giữ trong `%LOCALAPPDATA%\Pilune\chup\`.
pub const HISTORY_LIMIT: usize = 20;

static HISTORY_SEQ: AtomicU64 = AtomicU64::new(0);

/// Dữ liệu sẵn sàng đặt vào clipboard (tách khỏi lời gọi `SetClipboardData` để kiểm thử không đụng clipboard thật).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardImage {
    /// Ảnh PNG nén không mất dữ liệu (định dạng đăng ký `"PNG"`).
    pub png: Vec<u8>,
    /// Khối `CF_DIB` 32bpp `BI_RGB` lật từ dưới lên để mọi app Windows cũ và mới đều dán được.
    pub dib: Vec<u8>,
}

/// Mã hoá `Bitmap` (BGRA 32bpp) sang PNG nén bằng WIC.
pub fn encode_png(bmp: &Bitmap) -> io::Result<Vec<u8>> {
    if bmp.w == 0 || bmp.h == 0 || bmp.px.len() < (bmp.w as usize) * (bmp.h as usize) * 4 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("ảnh rỗng", "Empty image")));
    }
    let _com = ComGuard::init();
    // SAFETY: COM đã khởi tạo qua `ComGuard`; WIC ghi PNG vào `IStream` trên `HGLOBAL` do COM quản lý.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(io::Error::other)?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(io::Error::other)?;
        let encoder: IWICBitmapEncoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(io::Error::other)?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(io::Error::other)?;

        let mut frame = None;
        let mut props = None;
        encoder
            .CreateNewFrame(&mut frame, &mut props)
            .map_err(io::Error::other)?;
        let frame = frame.ok_or_else(|| io::Error::other(t!("không tạo được khung PNG", "Cannot create PNG frame")))?;
        frame.Initialize(props.as_ref()).map_err(io::Error::other)?;
        frame.SetSize(bmp.w, bmp.h).map_err(io::Error::other)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).map_err(io::Error::other)?;
        let stride = bmp.w * 4;
        frame
            .WritePixels(bmp.h, stride, &bmp.px[..(bmp.h as usize) * (stride as usize)])
            .map_err(io::Error::other)?;
        frame.Commit().map_err(io::Error::other)?;
        encoder.Commit().map_err(io::Error::other)?;

        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME).map_err(io::Error::other)?;
        let len = stat.cbSize as usize;
        let hglobal = GetHGlobalFromStream(&stream).map_err(io::Error::other)?;
        let ptr = GlobalLock(hglobal).cast::<u8>();
        if ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
        let _ = GlobalUnlock(hglobal);
        Ok(bytes)
    }
}

/// Giải mã PNG từ bộ nhớ về `Bitmap` (BGRA 32bpp nhân sẵn alpha).
pub fn decode_png(bytes: &[u8]) -> io::Result<Bitmap> {
    if bytes.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, t!("dữ liệu PNG rỗng", "Empty PNG data")));
    }
    let _com = ComGuard::init();
    // SAFETY: COM đã khởi tạo qua `ComGuard`; WIC giải mã từ `IStream` nội bộ sang 32bppPBGRA.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(io::Error::other)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(|| io::Error::other(t!("không tạo được luồng đọc", "Cannot open input stream")))?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .map_err(io::Error::other)?;
        let frame = decoder.GetFrame(0).map_err(io::Error::other)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(io::Error::other)?;
        if w == 0 || h == 0 || u64::from(w)*u64::from(h)>64_000_000 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, t!("kích thước ảnh không hợp lệ", "Invalid image size")));
        }
        let conv = factory.CreateFormatConverter().map_err(io::Error::other)?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .map_err(io::Error::other)?;
        let stride = w * 4;
        let mut px = vec![0u8; (stride as usize) * (h as usize)];
        conv.CopyPixels(std::ptr::null(), stride, &mut px)
            .map_err(io::Error::other)?;
        Ok(Bitmap { w, h, px })
    }
}

/// Tạo đồng thời dữ liệu `"PNG"` và `CF_DIB` từ ảnh chụp mà không chạm clipboard thật của máy.
pub fn build_clipboard_image(bmp: &Bitmap) -> io::Result<ClipboardImage> {
    let png = encode_png(bmp)?;
    let row_bytes = (bmp.w as usize) * 4;
    let img_bytes = row_bytes * (bmp.h as usize);
    let hdr = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: bmp.w as i32,
        // Dương là DIB lật từ dưới lên (tương thích rộng nhất với mọi app Windows).
        biHeight: bmp.h as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: img_bytes as u32,
        ..Default::default()
    };
    let mut dib = Vec::with_capacity(size_of::<BITMAPINFOHEADER>() + img_bytes);
    // SAFETY: `BITMAPINFOHEADER` là kiểu POD đóng gói C không chứa byte chưa khởi tạo.
    dib.extend_from_slice(unsafe {
        std::slice::from_raw_parts((&raw const hdr).cast::<u8>(), size_of::<BITMAPINFOHEADER>())
    });
    for y in (0..bmp.h as usize).rev() {
        let start = y * row_bytes;
        dib.extend_from_slice(&bmp.px[start..start + row_bytes]);
    }
    Ok(ClipboardImage { png, dib })
}

/// Đặt ảnh đã chuẩn bị vào clipboard Windows (chỉ gọi từ tương tác thật của người dùng).
pub fn copy_image_to_clipboard(owner: HWND, img: &ClipboardImage) -> io::Result<()> {
    // SAFETY: Clipboard mở và đóng trên cùng luồng; các khối `GMEM_MOVEABLE` thuộc Windows khi đặt thành công.
    unsafe {
        let mut tries = 0;
        while let Err(e) = OpenClipboard(Some(owner)) {
            tries += 1;
            if tries == 5 {
                return Err(e.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let result = (|| {
            EmptyClipboard()?;
            let png_fmt = RegisterClipboardFormatW(w!("PNG"));
            if png_fmt != 0 {
                put_clipboard(png_fmt, &img.png)?;
            }
            put_clipboard(u32::from(CF_DIB.0), &img.dib)
        })();
        let _ = CloseClipboard();
        result
    }
}

fn put_clipboard(format: u32, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: Cấp khối vừa đủ `bytes.len()`, giải phóng nếu không bàn giao được cho Windows.
    unsafe {
        let block: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let dst = GlobalLock(block).cast::<u8>();
        if dst.is_null() {
            let err = io::Error::last_os_error();
            let _ = GlobalFree(Some(block));
            return Err(err);
        }
        dst.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        let _ = GlobalUnlock(block);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(block.0))) {
            let _ = GlobalFree(Some(block));
            return Err(e.into());
        }
    }
    Ok(())
}

/// Thư mục lưu mặc định `Ảnh\Pilune`, hoặc thư mục người dùng đã đặt trong Cài đặt.
pub fn resolve_save_dir(custom: &str) -> PathBuf {
    save_dir(custom, &FOLDERID_Pictures, "Pictures")
}

/// The same for recordings.
pub fn video_dir(custom: &str) -> PathBuf {
    save_dir(custom, &FOLDERID_Videos, "Videos")
}

/// The chosen folder, or `Pilune` in this folder of the user.
fn save_dir(custom: &str, known: &windows::core::GUID, usual: &str) -> PathBuf {
    let trimmed = custom.trim();
    if !trimmed.is_empty() {
        return PathBuf::from(trimmed);
    }
    // SAFETY: `SHGetKnownFolderPath` cấp chuỗi UTF-16 kết thúc NUL, sao chép xong mới `CoTaskMemFree`.
    unsafe {
        if let Ok(ptr) = SHGetKnownFolderPath(known, KF_FLAG_DEFAULT, None) {
            let path = OsString::from_wide(ptr.as_wide());
            CoTaskMemFree(Some(ptr.0.cast()));
            return PathBuf::from(path).join("Pilune");
        }
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(usual)
        .join("Pilune")
}

/// Tạo tên file theo ngày giờ (`YYYY-MM-DD_HH-MM-SS`) theo giờ địa phương hiện tại.
pub fn local_stamp_now() -> String {
    // SAFETY: `GetLocalTime` trả giờ hệ thống địa phương không có con trỏ ngoài.
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

/// Lưu `png_bytes` vào `dir` với tên `pilune-<stamp>.png`, tự thêm hậu tố `-2`, `-3`… bằng `create_new` nếu trùng.
pub fn save_unique_png(dir: &Path, stamp: &str, png_bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    for n in 1u32..10_000 {
        let name = if n == 1 {
            format!("pilune-{stamp}.png")
        } else {
            format!("pilune-{stamp}-{n}.png")
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(png_bytes)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, t!("không tìm được tên file trống", "No free filename")))
}

/// Lưu bản lịch sử vào `history_dir` và xoá các ảnh cũ hơn để luôn giữ tối đa [`HISTORY_LIMIT`] (20) ảnh.
pub fn save_history(history_dir: &Path, png_bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(history_dir)?;
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let seq = HISTORY_SEQ.fetch_add(1, Ordering::Relaxed) % 10_000;
    let mut created = None;
    for extra in 0..1000u64 {
        let name = format!("{ms:016}-{:04}.png", (seq + extra) % 10_000);
        let path = history_dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(png_bytes)?;
                created = Some(path);
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let path = created.ok_or_else(|| io::Error::other(t!("không tạo được file lịch sử", "Cannot create history file")))?;
    prune_history(history_dir, HISTORY_LIMIT);
    Ok(path)
}

fn png_entries_newest_first(dir: &Path) -> Vec<(String, PathBuf, Unix)> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<(String, PathBuf, Unix)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_str()?;
            if !ext.eq_ignore_ascii_case("png") {
                return None;
            }
            let name = p.file_name()?.to_string_lossy().into_owned();
            // Bản thu nhỏ không thuộc 20 ảnh chụp tạm.
            if name.rsplit_once("-pilune-").is_some_and(|(_,tail)|tail.trim_end_matches(".png").parse::<u32>().is_ok()){return None;}
            let unix = parse_history_unix(&name).unwrap_or_else(|| {
                e.metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as Unix)
            });
            Some((name, p, unix))
        })
        .collect();
    entries.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(&a.0)));
    entries
}

fn parse_history_unix(name: &str) -> Option<Unix> {
    let prefix=name.split('-').next()?;
    if prefix.len()!=16 {return None;}
    let ms: u64 = prefix.parse().ok()?;
    Some((ms / 1_000) as Unix)
}

fn prune_history(dir: &Path, limit: usize) {
    let entries = png_entries_newest_first(dir);
    for (_, path, _) in entries.into_iter().skip(limit) {
        let _ = fs::remove_file(path);
    }
}

fn decode_thumb(bytes: &[u8], side: u32) -> Option<(u32, u32, Pic)> {
    let _com = ComGuard::init();
    // SAFETY: COM đã khởi tạo; WIC thu nhỏ ảnh trực tiếp trong luồng giải mã để ít tốn RAM.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = SHCreateMemStream(Some(bytes))?;
        let frame = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?
            .GetFrame(0)
            .ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let long = w.max(h).max(side);
        let fit = |v: u32| ((u64::from(v) * u64::from(side) / u64::from(long)) as u32).max(1);
        let (tw, th) = (fit(w), fit(h));
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
            .ok()?;
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut px = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
        Some((w, h, Pic(Arc::new(Bitmap { w: tw, h: th, px }))))
    }
}

/// Đọc tối đa [`HISTORY_LIMIT`] ảnh gần nhất (mới nhất đứng trước) kèm ảnh nhỏ cạnh `thumb_side`.
pub fn list_history(history_dir: &Path, thumb_side: u32) -> Vec<HistoryItem> {
    png_entries_newest_first(history_dir)
        .into_iter()
        .take(HISTORY_LIMIT)
        .filter_map(|(name, path, at)| {
            let bytes = fs::read(&path).ok()?;
            let (w, h, thumb) = decode_thumb(&bytes, thumb_side)?;
            Some(HistoryItem {
                path: path.to_string_lossy().into_owned(),
                name,
                w,
                h,
                at,
                thumb: Some(thumb),
            })
        })
        .collect()
}

/// Đọc lại toàn bộ ảnh PNG từ đường dẫn để mở lại phần vẽ.
pub fn load_png_file(path: &Path) -> io::Result<Bitmap> {
    let bytes = fs::read(path)?;
    decode_png(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "pilune-snap-{tag}-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_bitmap(w: u32, h: u32, seed: u8) -> Bitmap {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                px[i] = seed.wrapping_add(x as u8);
                px[i + 1] = (y as u8).wrapping_mul(3);
                px[i + 2] = 200u8.wrapping_sub(seed);
                px[i + 3] = 255;
            }
        }
        Bitmap { w, h, px }
    }

    #[test]
    fn builds_clipboard_png_and_dib_without_touching_system_clipboard() {
        let bmp = sample_bitmap(32, 16, 42);
        let clip = build_clipboard_image(&bmp).expect("tạo dữ liệu clipboard ảnh phải thành công");

        // PNG có chữ ký chuẩn và giải mã ngược về đúng pixel gốc.
        assert!(clip.png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        let back = decode_png(&clip.png).expect("giải mã PNG phải thành công");
        assert_eq!((back.w, back.h), (32, 16));
        assert_eq!(back.px, bmp.px);

        // DIB có header 40 byte, 32bpp bottom-up: hàng 0 của DIB là hàng cuối cùng của bmp.
        assert_eq!(clip.dib.len(), 40 + 32 * 16 * 4);
        assert_eq!(u32::from_le_bytes(clip.dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(clip.dib[4..8].try_into().unwrap()), 32);
        assert_eq!(i32::from_le_bytes(clip.dib[8..12].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes(clip.dib[14..16].try_into().unwrap()), 32);
        let last_row_src = (15 * 32 * 4) as usize;
        assert_eq!(&clip.dib[40..40 + 32 * 4], &bmp.px[last_row_src..last_row_src + 32 * 4]);
    }

    #[test]
    fn unique_save_filenames_never_collide_on_same_second() {
        let dir = TempDir::new("unique");
        let png = encode_png(&sample_bitmap(8, 8, 7)).unwrap();
        let mut names = Vec::new();
        for _ in 0..5 {
            let p = save_unique_png(&dir.0, "2026-12-25_18-30-00", &png).unwrap();
            assert!(p.is_file());
            names.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
        assert_eq!(
            names,
            [
                "pilune-2026-12-25_18-30-00.png",
                "pilune-2026-12-25_18-30-00-2.png",
                "pilune-2026-12-25_18-30-00-3.png",
                "pilune-2026-12-25_18-30-00-4.png",
                "pilune-2026-12-25_18-30-00-5.png",
            ]
        );
    }

    #[test]
    fn history_keeps_exact_20_newest_images_and_loads_thumbnails() {
        let dir = TempDir::new("history");
        let mut saved = Vec::new();
        for i in 0..25u8 {
            let bmp = sample_bitmap(40 + u32::from(i), 20, i);
            let png = encode_png(&bmp).unwrap();
            let path = save_history(&dir.0, &png).unwrap();
            saved.push(path);
        }

        let files: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .collect();
        assert_eq!(files.len(), HISTORY_LIMIT, "phải giữ đúng 20 ảnh gần nhất");

        let list = list_history(&dir.0, 48);
        assert_eq!(list.len(), HISTORY_LIMIT);
        // Ảnh mới nhất (i = 24, w = 64) đứng đầu; ảnh cũ nhất còn lại (i = 5, w = 45) đứng cuối.
        assert_eq!(list[0].w, 64);
        assert_eq!(list[HISTORY_LIMIT - 1].w, 45);
        assert!(list[0].thumb.is_some());

        // Mở lại ảnh đầu tiên ra đúng kích thước gốc.
        let reopened = load_png_file(Path::new(&list[0].path)).unwrap();
        assert_eq!((reopened.w, reopened.h), (64, 20));
    }
}
