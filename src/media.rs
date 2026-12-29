//! 图片与附件资源管理（T29/T30/T31）。
//!
//! 负责：
//! - 未命名文档中的图片暂存（`pending-image://…`），保存时写入 `images/` 并改写成相对路径；
//! - 扫描/重写富文本节点与备注 HTML 中的 `<img src>`，生成附件清单；
//! - 另存为时把图片资源复制到目标目录并改写为新相对路径（不覆盖同名不同内容文件、不删外部原件）；
//! - 清理 `<地图目录>/images/` 下未被引用的文件（先预览，实际执行移入备份目录而非永久删除）；
//! - 可选的 ZIP 打包/解包（无外部依赖的 ZIP 读写；读取兼容 Stored/Deflate）。
//!
//! 所有写操作都只新增/改写地图目录或目标目录内的文件，绝不移动或删除用户提供的外部原件。

use crate::mm;
use crate::model::{MindMap, Node, NodeId};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// 未命名文档中待保存图片的引用前缀。
pub const PENDING_PREFIX: &str = "pending-image://";
/// 支持的位图扩展名。
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// 路径扩展名是否为支持的图片格式（不区分大小写）。
pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// 由文件名推断图片 MIME。
pub fn mime_from_name(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "png" => "image/png",
        _ => "image/png",
    }
}

/// 剪贴板粘贴优先级：有外部文字时始终走文字粘贴（文字剪贴板不回退），
/// 仅当没有文字且剪贴板有图片时才作为图片粘贴。
pub fn choose_clipboard_paste(external_text: Option<&str>, has_image: bool) -> &'static str {
    if external_text.map(|s| !s.trim().is_empty()).unwrap_or(false) {
        "text"
    } else if has_image {
        "image"
    } else {
        "text"
    }
}

/// 从系统剪贴板读取到的图片条目（截图/编码位图或文件管理器复制的图片文件）。
#[derive(Clone, Debug)]
pub enum ClipboardImageItem {
    /// 剪贴板图片原始编码字节（PNG / JPEG / GIF / WebP 等，BMP 会转码为 PNG）
    ImageBytes { name: String, bytes: Vec<u8> },
    /// 剪贴板文件列表中的本地图片路径（如资源管理器 Ctrl+C 复制的图片文件）
    FilePath(PathBuf),
}

/// 裁切 PNG 字节流至 `IEND` chunk 末尾（含 4 字节 CRC），兼容 Windows `GlobalSize()` 尾随 0 填充。
///
/// 若输入不是合法 PNG 魔数或未找到完整 `IEND`，原样返回输入切片。
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn trim_png_to_iend(bytes: &[u8]) -> &[u8] {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[..8] != PNG_SIG {
        return bytes;
    }
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let Some(end) = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .filter(|&end| end <= bytes.len())
        else {
            break;
        };
        if chunk_type == b"IEND" {
            return &bytes[..end];
        }
        pos = end;
    }
    bytes
}

/// 把单行剪贴板文本解析为本地图片路径（兼容成对引号与 `file://` URL）。
fn parse_single_image_path(line: &str) -> Option<PathBuf> {
    let mut s = line.trim();
    if s.is_empty() {
        return None;
    }
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s = s[1..s.len() - 1].trim();
    }
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let path_str = if lower.starts_with("file://") {
        let mut p = percent_decode(&s[7..]);
        if let Some(rest) = p.strip_prefix("localhost") {
            p = rest.to_string();
        }
        if cfg!(windows)
            && p.len() >= 3
            && p.starts_with('/')
            && p.as_bytes()[1].is_ascii_alphabetic()
            && p.as_bytes()[2] == b':'
        {
            p = p[1..].to_string();
        }
        p
    } else {
        s.to_string()
    };
    let path = PathBuf::from(path_str);
    if path.is_file() && is_image_path(&path) {
        Some(path)
    } else {
        None
    }
}

/// 解析剪贴板纯文本是否为 1 行或多行本地存在的图片文件路径（含引号或 `file://` URL）。
///
/// 只有当所有非空行均指向本地存在且受支持的图片文件时才返回路径列表，否则返回空列表。
pub fn parse_clipboard_image_paths(text: &str) -> Vec<PathBuf> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let Some(path) = parse_single_image_path(line) else {
            return Vec::new();
        };
        out.push(path);
    }
    out
}

/// 从剪贴板 HTML 片段中提取 `<img src="...">` 对应的图片条目（支持常见位图 data URI 与本地文件）。
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn extract_images_from_clipboard_html(html: &str) -> Vec<ClipboardImageItem> {
    use base64::Engine as _;
    let mut out = Vec::new();
    for src in html_image_srcs(html) {
        let trimmed = src.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("data:") {
            let Some(comma_idx) = rest.find(',') else {
                continue;
            };
            let header = &rest[..comma_idx];
            if !header.contains(";base64") {
                continue;
            }
            let mime = header.split(';').next().unwrap_or("").trim();
            let (name, is_bmp) = match mime {
                "image/png" => ("screenshot.png", false),
                "image/jpeg" | "image/jpg" => ("clipboard.jpg", false),
                "image/gif" => ("clipboard.gif", false),
                "image/webp" => ("clipboard.webp", false),
                "image/bmp" | "image/x-ms-bmp" => ("screenshot.png", true),
                _ => continue,
            };
            let payload = &trimmed["data:".len() + comma_idx + 1..];
            let compact: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(compact.as_bytes())
            else {
                continue;
            };
            let checked = if !is_bmp {
                trim_png_to_iend(&bytes)
            } else {
                &bytes
            };
            let Ok(decoded) = image::load_from_memory(checked) else {
                continue;
            };
            if decoded.width() == 0 || decoded.height() == 0 {
                continue;
            }
            let final_bytes = if is_bmp {
                let mut png = Vec::new();
                if decoded
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .is_err()
                {
                    continue;
                }
                png
            } else {
                checked.to_vec()
            };
            out.push(ClipboardImageItem::ImageBytes {
                name: name.to_string(),
                bytes: final_bytes,
            });
        } else if let Some(path) = parse_single_image_path(trimmed) {
            out.push(ClipboardImageItem::FilePath(path));
        }
    }
    out
}

/// 将 RGBA 像素数组编码为 PNG 字节流。
#[cfg(not(target_os = "android"))]
fn encode_rgba_to_png(width: u32, height: u32, rgba_bytes: Vec<u8>) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))?;
    if rgba_bytes.len() != expected {
        return None;
    }
    let rgba = image::RgbaImage::from_raw(width, height, rgba_bytes)?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Windows 原生剪贴板读取实现（零新依赖）：
/// 覆盖 CF_HDROP、PNG/image/png/WebP/JPEG/JFIF/GIF/BMP、CF_BITMAP(GetDIBits)、CF_DIB、HTML Format。
#[cfg(target_os = "windows")]
mod win_clipboard {
    use super::*;
    use core::ffi::c_void;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    const CF_BITMAP: u32 = 2;
    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    #[cfg(not(test))]
    const CF_DIBV5: u32 = 17;
    #[cfg(not(test))]
    const CF_UNICODETEXT: u32 = 13;
    #[cfg(not(test))]
    const CF_TEXT: u32 = 1;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const MAX_DIM: u32 = 16_384;
    const MAX_PIXELS_BYTES: usize = 256 * 1024 * 1024;

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    struct WinBitmap {
        bm_type: i32,
        bm_width: i32,
        bm_height: i32,
        bm_width_bytes: i32,
        bm_planes: u16,
        bm_bits_pixel: u16,
        bm_bits: *mut c_void,
    }

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
        #[cfg(not(test))]
        fn EnumClipboardFormats(format: u32) -> u32;
        #[cfg(not(test))]
        fn GetClipboardFormatNameW(format: u32, buf: *mut u16, max_count: i32) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hmem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(hmem: *mut c_void) -> i32;
        fn GlobalSize(hmem: *mut c_void) -> usize;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            clines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(hdrop: *mut c_void, i_file: u32, lpsz_file: *mut u16, cch: u32) -> u32;
    }

    /// RAII 剪贴板锁：打开时最多重试 6 次（兼容截图工具刚写入剪贴板的短暂占用）。
    struct WinClipboardGuard;

    impl WinClipboardGuard {
        fn open() -> Option<Self> {
            for attempt in 0..6 {
                // SAFETY：传入空窗口句柄打开当前线程剪贴板。
                if unsafe { OpenClipboard(core::ptr::null_mut()) } != 0 {
                    return Some(Self);
                }
                if attempt + 1 < 6 {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            None
        }
    }

    impl Drop for WinClipboardGuard {
        fn drop(&mut self) {
            // SAFETY：与成功的 OpenClipboard 成对调用。
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn register_format(name: &str) -> Option<u32> {
        let mut wide: Vec<u16> = std::ffi::OsStr::new(name).encode_wide().collect();
        wide.push(0);
        // SAFETY：wide 以 NUL 结尾。
        let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
        if id == 0 {
            None
        } else {
            Some(id)
        }
    }

    fn read_clipboard_format_bytes(format: u32) -> Option<Vec<u8>> {
        // SAFETY：调用方已持有 WinClipboardGuard。
        unsafe {
            if IsClipboardFormatAvailable(format) == 0 {
                return None;
            }
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            let size = GlobalSize(handle);
            if size == 0 || size > MAX_PIXELS_BYTES {
                return None;
            }
            let ptr = GlobalLock(handle) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let bytes = core::slice::from_raw_parts(ptr, size).to_vec();
            let _ = GlobalUnlock(handle);
            Some(bytes)
        }
    }

    fn read_cf_hdrop() -> Vec<ClipboardImageItem> {
        let mut out = Vec::new();
        // SAFETY：调用方已持有 WinClipboardGuard。
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return out;
            }
            let hdrop = GetClipboardData(CF_HDROP);
            if hdrop.is_null() {
                return out;
            }
            let count = DragQueryFileW(hdrop, u32::MAX, core::ptr::null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, core::ptr::null_mut(), 0);
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; len as usize + 1];
                let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                if got == 0 {
                    continue;
                }
                let path = PathBuf::from(OsString::from_wide(&buf[..got as usize]));
                if path.is_file() && is_image_path(&path) {
                    out.push(ClipboardImageItem::FilePath(path));
                }
            }
        }
        out
    }

    fn read_encoded_images() -> Option<ClipboardImageItem> {
        const FORMATS: &[(&str, &str, bool)] = &[
            ("PNG", "screenshot.png", false),
            ("image/png", "screenshot.png", false),
            ("image/webp", "clipboard.webp", false),
            ("WEBP", "clipboard.webp", false),
            ("image/jpeg", "clipboard.jpg", false),
            ("JFIF", "clipboard.jpg", false),
            ("JPEG", "clipboard.jpg", false),
            ("image/gif", "clipboard.gif", false),
            ("GIF", "clipboard.gif", false),
            ("image/bmp", "screenshot.png", true),
        ];
        for &(fmt_name, file_name, is_bmp) in FORMATS {
            let Some(fmt_id) = register_format(fmt_name) else {
                continue;
            };
            let Some(raw) = read_clipboard_format_bytes(fmt_id) else {
                continue;
            };
            let slice = if file_name == "screenshot.png" && !is_bmp {
                trim_png_to_iend(&raw)
            } else {
                raw.as_slice()
            };
            let Ok(decoded) = image::load_from_memory(slice) else {
                continue;
            };
            if decoded.width() == 0 || decoded.height() == 0 {
                continue;
            }
            let bytes = if is_bmp {
                let mut png = Vec::new();
                if decoded
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .is_err()
                {
                    continue;
                }
                png
            } else {
                slice.to_vec()
            };
            return Some(ClipboardImageItem::ImageBytes {
                name: file_name.to_string(),
                bytes,
            });
        }
        None
    }

    fn read_cf_bitmap_png() -> Option<ClipboardImageItem> {
        // SAFETY：调用方已持有 WinClipboardGuard。
        unsafe {
            if IsClipboardFormatAvailable(CF_BITMAP) == 0 {
                return None;
            }
            let hbm = GetClipboardData(CF_BITMAP);
            if hbm.is_null() {
                return None;
            }
            let mut bm = WinBitmap {
                bm_type: 0,
                bm_width: 0,
                bm_height: 0,
                bm_width_bytes: 0,
                bm_planes: 0,
                bm_bits_pixel: 0,
                bm_bits: core::ptr::null_mut(),
            };
            let got = GetObjectW(
                hbm,
                core::mem::size_of::<WinBitmap>() as i32,
                (&mut bm as *mut WinBitmap).cast(),
            );
            if got == 0 || bm.bm_width <= 0 || bm.bm_height <= 0 {
                return None;
            }
            let w = bm.bm_width as u32;
            let h = bm.bm_height as u32;
            if w > MAX_DIM || h > MAX_DIM {
                return None;
            }
            let total = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
            if total > MAX_PIXELS_BYTES {
                return None;
            }
            let hdc = GetDC(core::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let mut bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: core::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: bm.bm_width,
                    // 负高度请求自顶向下的 RGB 像素行顺序。
                    bi_height: -bm.bm_height,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: total as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bgra = vec![0u8; total];
            let lines = GetDIBits(
                hdc,
                hbm,
                0,
                h,
                bgra.as_mut_ptr().cast(),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(core::ptr::null_mut(), hdc);
            if lines <= 0 {
                return None;
            }
            let all_alpha_zero = bgra.chunks_exact(4).all(|px| px[3] == 0);
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2); // BGRA -> RGBA
                if all_alpha_zero {
                    px[3] = 255;
                }
            }
            let png = encode_rgba_to_png(w, h, bgra)?;
            Some(ClipboardImageItem::ImageBytes {
                name: "screenshot.png".to_string(),
                bytes: png,
            })
        }
    }

    fn read_cf_dib_png() -> Option<ClipboardImageItem> {
        let dib = read_clipboard_format_bytes(CF_DIB)?;
        if dib.len() < 40 {
            return None;
        }
        let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
        if header_size < 40 || header_size > dib.len() {
            return None;
        }
        let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
        let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
        let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]) as usize;
        let palette_bytes = if clr_used > 0 {
            clr_used.saturating_mul(4)
        } else if bit_count <= 8 {
            (1usize << bit_count).saturating_mul(4)
        } else if compression == 3 && header_size == 40 {
            // BI_BITFIELDS 额外 3 个 DWORD 掩码
            12
        } else {
            0
        };
        let off_bits = 14usize
            .checked_add(header_size)?
            .checked_add(palette_bytes)?;
        let file_size = 14usize.checked_add(dib.len())?;
        let mut bmp = Vec::with_capacity(file_size);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&(off_bits as u32).to_le_bytes());
        bmp.extend_from_slice(&dib);
        let decoded = image::load_from_memory(&bmp).ok()?;
        let mut png = Vec::new();
        decoded
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        Some(ClipboardImageItem::ImageBytes {
            name: "screenshot.png".to_string(),
            bytes: png,
        })
    }

    fn read_html_images() -> Vec<ClipboardImageItem> {
        let Some(fmt_id) = register_format("HTML Format") else {
            return Vec::new();
        };
        let Some(bytes) = read_clipboard_format_bytes(fmt_id) else {
            return Vec::new();
        };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let html = String::from_utf8_lossy(&bytes[..end]);
        extract_images_from_clipboard_html(&html)
    }

    /// 按可靠性顺序读取 Windows 剪贴板图片。
    pub(super) fn read_images() -> Vec<ClipboardImageItem> {
        if let Some(_guard) = WinClipboardGuard::open() {
            let files = read_cf_hdrop();
            if !files.is_empty() {
                return files;
            }
            if let Some(item) = read_encoded_images() {
                return vec![item];
            }
            if let Some(item) = read_cf_bitmap_png() {
                return vec![item];
            }
            if let Some(item) = read_cf_dib_png() {
                return vec![item];
            }
            let html_imgs = read_html_images();
            if !html_imgs.is_empty() {
                return html_imgs;
            }
        }
        // 最终兜底：arboard 读图（兼容其他边缘编码）。
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            if let Ok(img) = clipboard.get_image() {
                if let Some(png) =
                    encode_rgba_to_png(img.width as u32, img.height as u32, img.bytes.into_owned())
                {
                    return vec![ClipboardImageItem::ImageBytes {
                        name: "screenshot.png".to_string(),
                        bytes: png,
                    }];
                }
            }
        }
        Vec::new()
    }

    /// 返回当前 Windows 剪贴板前 6 个可用格式名（仅格式名，不含任何内容），用于无图诊断。
    #[cfg(not(test))]
    pub(super) fn format_summary() -> Option<String> {
        let _guard = WinClipboardGuard::open()?;
        let mut names = Vec::new();
        let mut fmt = 0u32;
        for _ in 0..64 {
            // SAFETY：调用方已持有 WinClipboardGuard。
            fmt = unsafe { EnumClipboardFormats(fmt) };
            if fmt == 0 {
                break;
            }
            let name = match fmt {
                CF_TEXT => "CF_TEXT".to_string(),
                CF_BITMAP => "CF_BITMAP".to_string(),
                CF_DIB => "CF_DIB".to_string(),
                CF_UNICODETEXT => "CF_UNICODETEXT".to_string(),
                CF_HDROP => "CF_HDROP".to_string(),
                CF_DIBV5 => "CF_DIBV5".to_string(),
                _ => {
                    let mut buf = [0u16; 128];
                    let len =
                        unsafe { GetClipboardFormatNameW(fmt, buf.as_mut_ptr(), buf.len() as i32) };
                    if len > 0 {
                        OsString::from_wide(&buf[..len as usize])
                            .to_string_lossy()
                            .to_string()
                    } else {
                        format!("format#{fmt}")
                    }
                }
            };
            if !names.contains(&name) {
                names.push(name);
            }
            if names.len() >= 6 {
                break;
            }
        }
        if names.is_empty() {
            None
        } else {
            Some(names.join(", "))
        }
    }
}

/// 读取系统剪贴板中的图片条目：优先读取文件列表中的本地图片文件（保留原格式与文件名），
/// 否则读取剪贴板常见图片格式与位图（PNG / JPEG / GIF / WebP / BMP / DIB / HTML img）。
#[cfg(target_os = "windows")]
pub fn clipboard_images() -> Vec<ClipboardImageItem> {
    win_clipboard::read_images()
}

/// 读取系统剪贴板中的图片条目：优先读取文件列表中的本地图片文件（保留原格式与文件名），
/// 否则读取剪贴板位图并编码为 PNG；没有图片或读取失败返回空列表。
#[cfg(all(not(target_os = "android"), not(target_os = "windows")))]
pub fn clipboard_images() -> Vec<ClipboardImageItem> {
    // 仅在桌面构建使用 arboard（已在 egui-winit 依赖图中，MIT/Apache-2.0）。
    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        return Vec::new();
    };
    // 1. 优先处理文件管理器 Ctrl+C 复制的图片文件列表。
    if let Ok(files) = clipboard.get().file_list() {
        let images: Vec<ClipboardImageItem> = files
            .into_iter()
            .filter(|p| p.is_file() && is_image_path(p))
            .map(ClipboardImageItem::FilePath)
            .collect();
        if !images.is_empty() {
            return images;
        }
    }
    // 2. 回退到剪贴板位图（截图工具 / 浏览器复制图片等）。
    let img = match clipboard.get_image() {
        Ok(img) => img,
        Err(arboard::Error::ContentNotAvailable) => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    let Some(out) = encode_rgba_to_png(img.width as u32, img.height as u32, img.bytes.into_owned())
    else {
        return Vec::new();
    };
    vec![ClipboardImageItem::ImageBytes {
        name: "screenshot.png".to_string(),
        bytes: out,
    }]
}

/// Android 暂无剪贴板图片后端：返回空列表，文字粘贴行为不受影响。
#[cfg(target_os = "android")]
pub fn clipboard_images() -> Vec<ClipboardImageItem> {
    Vec::new()
}

/// 返回当前剪贴板可用格式名摘要（仅 Windows 非测试环境，不含任何剪贴板内容）。
#[cfg(all(target_os = "windows", not(test)))]
pub fn clipboard_format_summary() -> Option<String> {
    win_clipboard::format_summary()
}

/// 非 Windows 或测试环境不读取宿主机剪贴板格式摘要。
#[cfg(any(not(target_os = "windows"), test))]
pub fn clipboard_format_summary() -> Option<String> {
    None
}

/// 读取系统剪贴板中的图片并编码为 PNG；没有图片或读取失败返回 `None`。
#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn clipboard_image_png() -> Option<Vec<u8>> {
    // 仅在桌面构建使用 arboard（已在 egui-winit 依赖图中，MIT/Apache-2.0）。
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let img = match clipboard.get_image() {
        Ok(img) => img,
        Err(arboard::Error::ContentNotAvailable) => return None,
        Err(_) => return None,
    };
    if img.width == 0 || img.height == 0 || img.bytes.len() != img.width * img.height * 4 {
        return None;
    }
    let rgba =
        image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Android 暂无剪贴板图片后端：返回 `None`，文字粘贴行为不受影响。
#[cfg(target_os = "android")]
#[allow(dead_code)]
pub fn clipboard_image_png() -> Option<Vec<u8>> {
    None
}

/// 读取系统剪贴板中的纯文本（统一 `\r\n` 为 `\n`）；空白、非桌面或测试环境返回 `None`。
#[cfg(all(not(target_os = "android"), not(test)))]
pub fn clipboard_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let text = clipboard.get_text().ok()?.replace("\r\n", "\n");
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Android 或测试环境不读取宿主机系统剪贴板文本，避免污染单元测试。
#[cfg(any(target_os = "android", test))]
pub fn clipboard_text() -> Option<String> {
    None
}

// ---------------------------------------------------------------------------
// HTML `<img src>` 扫描与重写
// ---------------------------------------------------------------------------

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel) = s[i..].find(';') {
                let end = i + rel;
                let entity = &s[i + 1..end];
                let replacement = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => entity
                        .strip_prefix("#x")
                        .or_else(|| entity.strip_prefix("#X"))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                        .and_then(char::from_u32),
                };
                if let Some(c) = replacement {
                    out.push(c);
                    i = end + 1;
                    continue;
                }
            }
        }
        if let Some(c) = s[i..].chars().next() {
            out.push(c);
            i += c.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// 一个 `<img src="…">` 属性值在原始 HTML 中的字节范围（仅值本身，不含引号）及解码后的值。
struct SrcSpan {
    start: usize,
    end: usize,
    value: String,
}

/// 找到 HTML 中所有 `<img>` 的 `src` 属性值范围；跳过注释，按引号规则解析属性。
fn img_src_spans(html: &str) -> Vec<SrcSpan> {
    let bytes = html.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = html[i..].find('<') else {
            break;
        };
        let open = i + rel;
        if html[open..].starts_with("<!--") {
            i = html[open + 4..]
                .find("-->")
                .map(|p| open + 4 + p + 3)
                .unwrap_or(bytes.len());
            continue;
        }
        // 找到标签结束的 `>`（尊重引号内的 `>`）。
        let mut j = open + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            let b = bytes[j];
            match quote {
                Some(q) if b == q => quote = None,
                Some(_) => {}
                None if b == b'"' || b == b'\'' => quote = Some(b),
                None if b == b'>' => break,
                None => {}
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let tag = &html[open + 1..j];
        let name_end = tag
            .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .unwrap_or(tag.len());
        let name = &tag[..name_end];
        if name.eq_ignore_ascii_case("img") {
            let base = open + 1 + name_end;
            let rest = &html[base..j];
            let rb = rest.as_bytes();
            let mut k = 0;
            while k < rb.len() {
                while k < rb.len() && (rb[k].is_ascii_whitespace() || rb[k] == b'/') {
                    k += 1;
                }
                if k >= rb.len() {
                    break;
                }
                let name_start = k;
                while k < rb.len() && !rb[k].is_ascii_whitespace() && rb[k] != b'=' && rb[k] != b'/'
                {
                    k += 1;
                }
                let attr_name = &rest[name_start..k];
                while k < rb.len() && rb[k].is_ascii_whitespace() {
                    k += 1;
                }
                let mut val_start = k;
                let mut val_end = k;
                if k < rb.len() && rb[k] == b'=' {
                    k += 1;
                    while k < rb.len() && rb[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    if k < rb.len() && (rb[k] == b'"' || rb[k] == b'\'') {
                        let q = rb[k];
                        k += 1;
                        val_start = k;
                        while k < rb.len() && rb[k] != q {
                            k += 1;
                        }
                        val_end = k;
                        if k < rb.len() {
                            k += 1;
                        }
                    } else {
                        val_start = k;
                        while k < rb.len() && !rb[k].is_ascii_whitespace() && rb[k] != b'/' {
                            k += 1;
                        }
                        val_end = k;
                    }
                }
                if attr_name.eq_ignore_ascii_case("src") && val_end > val_start {
                    let raw = &rest[val_start..val_end];
                    // 无引号时可能带尾部自闭合斜杠，这里已排除 `/`。
                    spans.push(SrcSpan {
                        start: base + val_start,
                        end: base + val_end,
                        value: decode_entities(raw),
                    });
                }
            }
        }
        i = j + 1;
    }
    spans
}

/// 提取 HTML 中出现的全部图片地址（按出现顺序去重）。
pub fn html_image_srcs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for span in img_src_spans(html) {
        let v = span.value.trim().to_string();
        if !v.is_empty() && seen.insert(v.clone()) {
            out.push(v);
        }
    }
    out
}

/// 按映射重写 HTML 中 `<img src>`；未命中的地址保持原样。返回（新 HTML，改写处数）。
pub fn rewrite_html_image_srcs(html: &str, mapping: &HashMap<String, String>) -> (String, usize) {
    let spans = img_src_spans(html);
    if spans.is_empty() || mapping.is_empty() {
        return (html.to_string(), 0);
    }
    let mut out = String::with_capacity(html.len() + 32);
    let mut last = 0usize;
    let mut changed = 0usize;
    for span in spans {
        let key = span.value.trim();
        if let Some(new_src) = mapping.get(key) {
            if new_src != key {
                out.push_str(&html[last..span.start]);
                out.push_str(&escape_attr(new_src));
                last = span.end;
                changed += 1;
            }
        }
    }
    if changed == 0 {
        return (html.to_string(), 0);
    }
    out.push_str(&html[last..]);
    (out, changed)
}

fn visit_nodes<'a>(node: &'a Node, f: &mut dyn FnMut(&'a Node)) {
    f(node);
    for child in &node.children {
        visit_nodes(child, f);
    }
}

fn visit_nodes_mut(node: &mut Node, f: &mut dyn FnMut(&mut Node)) {
    f(node);
    for child in &mut node.children {
        visit_nodes_mut(child, f);
    }
}

/// 按文档顺序收集全图引用的图片地址（去重）。
pub fn collect_image_srcs(map: &MindMap) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    visit_nodes(&map.root, &mut |node| {
        for html in [node.rich_html.as_deref(), node.note_html.as_deref()]
            .into_iter()
            .flatten()
        {
            for src in html_image_srcs(html) {
                if seen.insert(src.clone()) {
                    out.push(src);
                }
            }
        }
    });
    out
}

/// 在全图节点富文本与备注 HTML 中按映射重写图片地址；返回改写处数。
pub fn rewrite_map_image_srcs(map: &mut MindMap, mapping: &HashMap<String, String>) -> usize {
    if mapping.is_empty() {
        return 0;
    }
    let mut changed = 0usize;
    visit_nodes_mut(&mut map.root, &mut |node| {
        if let Some(html) = node.rich_html.as_deref() {
            let (new_html, n) = rewrite_html_image_srcs(html, mapping);
            if n > 0 {
                node.rich_html = Some(new_html);
                changed += n;
            }
        }
        if let Some(html) = node.note_html.as_deref() {
            let (new_html, n) = rewrite_html_image_srcs(html, mapping);
            if n > 0 {
                node.note_html = Some(new_html);
                changed += n;
            }
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// 路径与引用解析
// ---------------------------------------------------------------------------

/// 解码单字节 ASCII 十六进制字符（0-9 / a-f / A-F）。
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 百分号解码（按原始字节处理，避免 `%` 后紧跟多字节 UTF-8 字符时发生非字符边界切片 panic）。
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 判断图片地址是否为远程 URL。
pub fn is_remote_src(src: &str) -> bool {
    let lower = src.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// 判断图片地址是否为 data URI。
pub fn is_data_src(src: &str) -> bool {
    src.trim().to_ascii_lowercase().starts_with("data:")
}

/// 把本地图片地址解析成文件路径（相对路径基于 `base_dir`；支持 `file://`）。
pub fn resolve_local_src(src: &str, base_dir: Option<&Path>) -> Option<PathBuf> {
    let s = src.trim();
    if s.is_empty() || is_pending_image(s) || is_remote_src(s) || is_data_src(s) {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let path_str = if lower.starts_with("file://") {
        let mut p = percent_decode(&s[7..]);
        if let Some(rest) = p.strip_prefix("localhost") {
            p = rest.to_string();
        }
        if cfg!(windows)
            && p.len() >= 3
            && p.starts_with('/')
            && p.as_bytes()[1].is_ascii_alphabetic()
            && p.as_bytes()[2] == b':'
        {
            p = p[1..].to_string();
        }
        p
    } else {
        percent_decode(s)
    };
    let raw = PathBuf::from(path_str);
    if raw.is_absolute() {
        Some(raw)
    } else {
        base_dir.map(|dir| {
            if dir.as_os_str().is_empty() {
                raw.clone()
            } else {
                dir.join(&raw)
            }
        })
    }
}

/// 规范化路径（不访问文件系统）：转绝对路径并消去 `.` / `..`。
pub fn normalize_path(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 若 `file` 位于 `base` 之内，返回其相对路径；否则 `None`。
fn relative_inside(base: &Path, file: &Path) -> Option<PathBuf> {
    let b = normalize_path(base);
    let f = normalize_path(file);
    f.strip_prefix(&b).ok().map(|p| p.to_path_buf())
}

/// 把相对路径转成 ZIP/HTML 常用的 `/` 分隔字符串。
fn path_to_slash(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// 清理文件名中不安全字符，并确保扩展名可用。
fn sanitize_file_name(original: &str, fallback_ext: &str) -> String {
    let p = Path::new(original);
    let stem_raw = p
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("image");
    let stem: String = stem_raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = if stem.is_empty() {
        "image".to_string()
    } else {
        stem
    };
    let ext_raw = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let ext: String = ext_raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let ext = if ext.is_empty() {
        fallback_ext.to_string()
    } else {
        ext
    };
    format!("{stem}.{ext}")
}

/// 在 `dir` 中生成不冲突的图片文件名（如 `pic.png`、`pic-1.png`），不覆盖已有文件。
pub(crate) fn unique_image_name(dir: &Path, original: &str) -> String {
    let sanitized = sanitize_file_name(original, "png");
    let p = Path::new(&sanitized);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let mut candidate = format!("{stem}.{ext}");
    let mut i = 1usize;
    while dir.join(&candidate).exists() {
        candidate = format!("{stem}-{i}.{ext}");
        i += 1;
    }
    candidate
}

// ---------------------------------------------------------------------------
// 待保存图片暂存（未命名文档）
// ---------------------------------------------------------------------------

struct PendingAsset {
    name: String,
    bytes: Vec<u8>,
    mime: String,
}

static PENDING_ASSETS: OnceLock<Mutex<HashMap<String, PendingAsset>>> = OnceLock::new();
static PENDING_SEQ: AtomicU64 = AtomicU64::new(1);

fn pending_map() -> &'static Mutex<HashMap<String, PendingAsset>> {
    PENDING_ASSETS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 是否为待保存图片引用。
pub fn is_pending_image(src: &str) -> bool {
    src.trim().starts_with(PENDING_PREFIX)
}

/// 把未命名文档引用的图片暂存在内存中，返回 `pending-image://…` 引用。
pub fn register_pending_image(name: &str, bytes: Vec<u8>) -> String {
    let seq = PENDING_SEQ.fetch_add(1, Ordering::Relaxed);
    let token = format!("{PENDING_PREFIX}{}-{seq}", std::process::id());
    let file_name = sanitize_file_name(name, "png");
    let mime = mime_from_name(&file_name).to_string();
    if let Ok(mut guard) = pending_map().lock() {
        guard.insert(
            token.clone(),
            PendingAsset {
                name: file_name,
                bytes,
                mime,
            },
        );
    }
    token
}

/// 恢复一个已存在的待保存引用（保存写入失败回滚时使用，保持原 token 不变）。
pub fn restore_pending_image(token: &str, name: &str, bytes: Vec<u8>) {
    let file_name = sanitize_file_name(name, "png");
    let mime = mime_from_name(&file_name).to_string();
    if let Ok(mut guard) = pending_map().lock() {
        guard.insert(
            token.to_string(),
            PendingAsset {
                name: file_name,
                bytes,
                mime,
            },
        );
    }
}

/// 读取待保存图片的字节与 MIME（用于显示与保存）。
pub fn pending_image_bytes(token: &str) -> Option<(Vec<u8>, String)> {
    let key = token.trim();
    let guard = pending_map().lock().ok()?;
    guard
        .get(key)
        .map(|asset| (asset.bytes.clone(), asset.mime.clone()))
}

fn pending_image_name(token: &str) -> Option<String> {
    let key = token.trim();
    let guard = pending_map().lock().ok()?;
    guard.get(key).map(|asset| asset.name.clone())
}

fn remove_pending_image(token: &str) -> Option<PendingAsset> {
    let key = token.trim();
    pending_map().lock().ok()?.remove(key)
}

/// 把全图引用的待保存图片写入 `dest_base/images/`，返回 `(token -> 相对路径, 已写入的 token 列表)`。
///
/// 不修改地图也不消费内存暂存，由调用方在所有资源都就绪后统一改写/清理。
fn materialize_pending_images(
    map: &MindMap,
    dest_base: &Path,
) -> Result<(HashMap<String, String>, Vec<String>), String> {
    let base = if dest_base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dest_base
    };
    let srcs = collect_image_srcs(map);
    let images_dir = base.join("images");
    let mut mapping: HashMap<String, String> = HashMap::new();
    let mut written: Vec<String> = Vec::new();
    let mut created_dir = false;
    for src in srcs {
        if !is_pending_image(&src) {
            continue;
        }
        let Some((bytes, _mime)) = pending_image_bytes(&src) else {
            continue;
        };
        let name = pending_image_name(&src).unwrap_or_else(|| "image.png".to_string());
        if !created_dir {
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| format!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            created_dir = true;
        }
        let file_name = unique_image_name(&images_dir, &name);
        let dest = images_dir.join(&file_name);
        std::fs::write(&dest, &bytes)
            .map_err(|e| format!("写入待保存图片 {} 失败：{e}", dest.display()))?;
        mapping.insert(src.clone(), format!("images/{file_name}"));
        written.push(src);
    }
    Ok((mapping, written))
}

/// 把全图引用的待保存图片写入 `dest_base/images/` 并改写成相对路径。
///
/// `consume` 为 true 时写入成功后从内存暂存移除（保存流程）；为 false 时仅生成临时副本
/// （ZIP 打包流程，不破坏原未命名文档的显示）。
/// 返回 `token -> 相对路径` 映射，便于同时更新打开中的编辑器文本。
#[cfg(test)]
pub fn finalize_pending_images(
    map: &mut MindMap,
    dest_base: &Path,
    consume: bool,
) -> Result<HashMap<String, String>, String> {
    let (mapping, written) = materialize_pending_images(map, dest_base)?;
    // 所有文件都写成功后再消费内存暂存并改写引用，避免中途失败造成悬空 token。
    if consume {
        for token in &written {
            remove_pending_image(token);
        }
    }
    if !mapping.is_empty() {
        rewrite_map_image_srcs(map, &mapping);
    }
    Ok(mapping)
}

// ---------------------------------------------------------------------------
// 资源清单
// ---------------------------------------------------------------------------

/// 资源类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    /// 本地文件存在
    Local,
    /// 未命名文档的内存暂存图片
    Pending,
    /// 远程 URL（不发起网络请求）
    Remote,
    /// data URI 内嵌图片
    DataUri,
    /// 本地引用但文件不存在
    Missing,
}

impl ResourceKind {
    pub fn label(self) -> &'static str {
        match self {
            ResourceKind::Local => crate::i18n::trc("本地"),
            ResourceKind::Pending => crate::i18n::trc("待保存"),
            ResourceKind::Remote => crate::i18n::trc("远程"),
            ResourceKind::DataUri => crate::i18n::trc("内嵌"),
            ResourceKind::Missing => crate::i18n::trc("缺失"),
        }
    }

    /// 是否可立即放大/预览。
    pub fn previewable(self) -> bool {
        matches!(
            self,
            ResourceKind::Local | ResourceKind::Pending | ResourceKind::DataUri
        )
    }
}

/// 附件列表中的一项（按图片地址去重）。
#[derive(Clone, Debug)]
pub struct ResourceEntry {
    pub src: String,
    pub kind: ResourceKind,
    /// 本地引用解析后的路径（相对/绝对/外部均记录）
    pub resolved: Option<PathBuf>,
    pub size: Option<u64>,
    /// 引用它的节点（文档顺序、去重）
    pub node_ids: Vec<NodeId>,
    /// 出现的 HTML 字段次数（节点富文本 + 备注）
    pub references: usize,
}

/// 扫描全图图片引用并分类，生成附件列表。
pub fn collect_resources(map: &MindMap, base_dir: Option<&Path>) -> Vec<ResourceEntry> {
    let mut entries: Vec<ResourceEntry> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    visit_nodes(&map.root, &mut |node| {
        let mut per_node: Vec<String> = Vec::new();
        for html in [node.rich_html.as_deref(), node.note_html.as_deref()]
            .into_iter()
            .flatten()
        {
            for src in html_image_srcs(html) {
                let trimmed = src.trim().to_string();
                if trimmed.is_empty() {
                    continue;
                }
                let idx = *index.entry(trimmed.clone()).or_insert_with(|| {
                    entries.push(ResourceEntry {
                        src: trimmed.clone(),
                        kind: ResourceKind::Missing,
                        resolved: None,
                        size: None,
                        node_ids: Vec::new(),
                        references: 0,
                    });
                    entries.len() - 1
                });
                entries[idx].references += 1;
                if !per_node.contains(&trimmed) {
                    per_node.push(trimmed);
                    if !entries[idx].node_ids.contains(&node.id) {
                        entries[idx].node_ids.push(node.id);
                    }
                }
            }
        }
    });
    for entry in &mut entries {
        let src = entry.src.as_str();
        if is_pending_image(src) {
            entry.kind = ResourceKind::Pending;
            let exists = pending_image_bytes(src).is_some();
            entry.size = pending_image_bytes(src).map(|(b, _)| b.len() as u64);
            if !exists {
                // 暂存丢失（如进程重启后残留引用）按缺失处理，但不解析为路径。
                entry.kind = ResourceKind::Missing;
            }
        } else if is_remote_src(src) {
            entry.kind = ResourceKind::Remote;
        } else if is_data_src(src) {
            entry.kind = ResourceKind::DataUri;
        } else if let Some(path) = resolve_local_src(src, base_dir) {
            entry.resolved = Some(path.clone());
            match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => {
                    entry.kind = ResourceKind::Local;
                    entry.size = Some(meta.len());
                }
                _ => entry.kind = ResourceKind::Missing,
            }
        }
    }
    entries
}

// ---------------------------------------------------------------------------
// 保存/另存迁移
// ---------------------------------------------------------------------------

/// 保存前的资源迁移报告。
#[derive(Clone, Debug, Default)]
pub struct SaveResourceReport {
    /// 复制/写入到目标目录的资源数
    pub copied: usize,
    /// 目标位置已有相同内容而直接复用/保留引用的资源数
    pub reused: usize,
    /// 原位置缺失、未复制的引用（不阻塞保存）
    pub missing: Vec<String>,
    /// 被改写的图片引用处数
    pub rewritten: usize,
    /// T37：复制/写入目标 `icons/` 的自定义图标数
    pub icons_copied: usize,
    /// T37：复用/原地保留的自定义图标数
    pub icons_reused: usize,
    /// T37：缺失/非法而未复制的自定义图标引用（不阻塞保存）
    pub icons_missing: Vec<String>,
    /// T37：因改名或暂存物化而改写的图标引用处数
    pub icons_rewritten: usize,
}

fn read_same_file(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    if ma.len() != mb.len() {
        return false;
    }
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(ba), Ok(bb)) => ba == bb,
        _ => false,
    }
}

fn copy_into(from: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建资源目录 {}：{e}", parent.display()))?;
    }
    std::fs::copy(from, dest).map_err(|e| {
        format!(
            "复制图片 {} 到 {} 失败：{e}",
            from.display(),
            dest.display()
        )
    })?;
    Ok(())
}

/// 保存前准备资源：
/// - 未命名文档的暂存图片写入 `<目标目录>/images/`；
/// - 若目标目录与原目录不同（另存为/首次保存），把相对资源与外部绝对资源复制到目标目录，
///   并把地图中的引用改写为相对路径，使地图目录整体移动后仍可离线显示；
/// - 目标目录已有同名但内容不同的文件时自动生成不冲突的新文件名，不覆盖；
/// - 不删除也不移动任何原资源文件（外部原件保持不变）。
pub fn prepare_save_resources(
    map: &mut MindMap,
    old_base: Option<&Path>,
    new_base: &Path,
    consume_pending: bool,
) -> Result<(SaveResourceReport, HashMap<String, String>), String> {
    let new_base = if new_base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        new_base
    };
    let new_norm = normalize_path(new_base);
    let old_norm = old_base
        .filter(|p| !p.as_os_str().is_empty())
        .map(normalize_path);
    let mut report = SaveResourceReport::default();

    // 1) 暂存图片：总是写入目标目录（先不消费/不改写，等全部资源就绪后统一应用）。
    let (mut combined_mapping, pending_written) = materialize_pending_images(map, new_base)?;
    report.copied += combined_mapping.len();

    // 2) 换目录时迁移已有资源。
    let different_dir = old_norm.as_deref() != Some(new_norm.as_path());
    if different_dir {
        let srcs = collect_image_srcs(map);
        let mut mapping: HashMap<String, String> = HashMap::new();
        for src in srcs {
            if is_pending_image(&src) || is_remote_src(&src) || is_data_src(&src) {
                continue;
            }
            // 刚由暂存图片写入目标目录的路径：已经就位，不能再按旧目录解析为缺失。
            if combined_mapping.values().any(|v| v == &src) {
                continue;
            }
            let Some(old_path) = resolve_local_src(&src, old_norm.as_deref()) else {
                continue;
            };
            if !old_path.is_file() {
                report.missing.push(src);
                continue;
            }
            let file_name = old_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png");
            let inside_rel = old_norm
                .as_deref()
                .and_then(|base| relative_inside(base, &old_path))
                .filter(|rel| !rel.as_os_str().is_empty());
            if let Some(rel) = inside_rel {
                let rel_slash = path_to_slash(&rel);
                if rel_slash.is_empty() {
                    report.missing.push(src);
                    continue;
                }
                let dest = new_norm.join(&rel);
                let src_is_rel = !Path::new(&src).is_absolute()
                    && !src.to_ascii_lowercase().starts_with("file://");
                if normalize_path(&dest) == normalize_path(&old_path) {
                    // 目标就是原文件（同目录复用），无需复制。
                    report.reused += 1;
                    continue;
                }
                if dest.exists() {
                    if read_same_file(&old_path, &dest) {
                        report.reused += 1;
                        if !src_is_rel {
                            mapping.insert(src.clone(), rel_slash);
                        }
                    } else {
                        // 同名不同内容：生成不冲突名，避免覆盖目标目录已有文件。
                        let parent = dest.parent().unwrap_or(&new_norm);
                        let unique = unique_image_name(parent, file_name);
                        let new_dest = parent.join(&unique);
                        if new_dest.exists() {
                            report.reused += 1;
                        } else {
                            copy_into(&old_path, &new_dest)?;
                            report.copied += 1;
                        }
                        let new_rel = {
                            let rel_parent = path_to_slash(rel.parent().unwrap_or(Path::new("")));
                            if rel_parent.is_empty() {
                                unique
                            } else {
                                format!("{rel_parent}/{unique}")
                            }
                        };
                        mapping.insert(src.clone(), new_rel);
                    }
                } else {
                    copy_into(&old_path, &dest)?;
                    report.copied += 1;
                    if !src_is_rel || rel_slash != src.trim() {
                        mapping.insert(src.clone(), rel_slash);
                    }
                }
            } else {
                // 外部路径（旧版绝对路径或地图目录之外的文件）：复制进 images/ 并改写为相对路径。
                let images_dir = new_norm.join("images");
                std::fs::create_dir_all(&images_dir)
                    .map_err(|e| format!("无法创建图片目录 {}：{e}", images_dir.display()))?;
                let unique = unique_image_name(&images_dir, file_name);
                let dest = images_dir.join(&unique);
                if dest.exists() && read_same_file(&old_path, &dest) {
                    report.reused += 1;
                } else if dest.exists() {
                    let unique2 = unique_image_name(&images_dir, file_name);
                    let dest2 = images_dir.join(&unique2);
                    if dest2.exists() && read_same_file(&old_path, &dest2) {
                        report.reused += 1;
                    } else {
                        copy_into(&old_path, &dest2)?;
                        report.copied += 1;
                    }
                    mapping.insert(src.clone(), format!("images/{unique2}"));
                    continue;
                } else {
                    copy_into(&old_path, &dest)?;
                    report.copied += 1;
                }
                mapping.insert(src.clone(), format!("images/{unique}"));
            }
        }
        if !mapping.is_empty() {
            combined_mapping.extend(mapping);
        }
    }
    if !combined_mapping.is_empty() {
        report.rewritten += rewrite_map_image_srcs(map, &combined_mapping);
    }
    // T37：自定义图标随 T31 资源迁移（另存为/首次保存/打包共用）。
    // 暂存图标在此写入目标目录但不立即消费（保存失败时保留内存暂存，成功后由 app 清理）。
    let icon_report = crate::icons::prepare_save_icons(map, old_base, new_base, false)?;
    report.icons_copied = icon_report.copied;
    report.icons_reused = icon_report.reused;
    report.icons_missing = icon_report.missing;
    report.icons_rewritten = icon_report.rewritten;
    if consume_pending {
        for token in &pending_written {
            remove_pending_image(token);
        }
    }
    Ok((report, combined_mapping))
}

// ---------------------------------------------------------------------------
// 跨图复制（T26）：为待插入目标地图的复制子树迁移图片资源
// ---------------------------------------------------------------------------

/// 收集一组源节点（及其子树）富文本标题/备注引用的图片地址（按出现顺序去重）。
fn collect_image_srcs_in_nodes(nodes: &[&Node]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    fn rec(node: &Node, out: &mut Vec<String>, seen: &mut HashSet<String>) {
        for html in [node.rich_html.as_deref(), node.note_html.as_deref()]
            .into_iter()
            .flatten()
        {
            for src in html_image_srcs(html) {
                if seen.insert(src.clone()) {
                    out.push(src);
                }
            }
        }
        for child in &node.children {
            rec(child, out, seen);
        }
    }
    for node in nodes {
        rec(node, &mut out, &mut seen);
    }
    out
}

/// 便于 `unique_image_name` 的逆向查找：由 MIME 推断安全扩展名（最终由 `unique_image_name` 规范化）。
fn ext_from_mime(mime: &str) -> &'static str {
    match mime.to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        _ => "png",
    }
}

/// 跨图拖放复制（T26）：为将插入目标文档的复制子树迁移图片资源，复用保存/迁移（T29–T31）规则。
///
/// - `nodes`：本次要插入目标文档的顶层复制子树（尚未分配目标运行期 ID 的克隆节点）；
/// - `source_base`：源地图所在目录（未命名源文档为 `None`，相对 `src` 无法解析）；
/// - `target_base`：目标地图所在目录；`None` 表示目标未命名（尚未保存）。
///
/// 规则与 [`prepare_save_resources`] 一致：
/// - 目标已保存：
///   * `pending-image://` 暂存图片（源文档未保存时）写入 `<目标目录>/images/`（唯一名不覆盖）
///     并改写为 `<目标>/images/<name>`（**不消费**源文档的暂存 token，源图仍完整可用）；
///   * 源目录与目标目录不同时：位于源地图目录内的资源保持相对目录结构复制到目标目录（同名不同内容
///     用 `unique_image_name` 避让、相同内容复用；`images/x.png` 等仍引用原相对路径），源目录外或绝对
///     路径资源复制到 `<目标目录>/images/`（唯一名）并改写成 `images/<name>`；
///   * 源文件缺失/非普通文件：记入 `missing`、保持原引用，不阻断节点复制；data:/远程引用保持原样；
/// - 目标未保存：
///   * `pending-image://` 暂存图片以相同字节注册为**新的**暂存 token 并改写引用（避免两个未命名
///     文档共用 token 生命周期）；
///   * 可解析为本地文件的相对引用改写成源文件的绝对路径（与 `rich_image_src` 对未命名地图的规则一致）；
///     绝对/file:///data:/远程引用保持原样；
/// - 失败（创建目录/复制/写入失败）会删除本次新建的全部目标文件后再返回 `Err`；
///   绝不修改或删除源文件，也不覆盖目标已有文件；
/// - 调用方负责把返回的 `mapping` 只应用到被复制的节点（不要把整张目标地图交给
///   [`rewrite_map_image_srcs`]，以免误改目标图原有节点的同名字符串）。
pub fn migrate_copied_resources(
    nodes: &[&Node],
    source_base: Option<&Path>,
    target_base: Option<&Path>,
) -> Result<(HashMap<String, String>, SaveResourceReport), String> {
    let srcs = collect_image_srcs_in_nodes(nodes);
    let mut report = SaveResourceReport::default();
    let mut created: Vec<PathBuf> = Vec::new();
    fn rollback(created: &[PathBuf]) {
        for p in created {
            let _ = std::fs::remove_file(p);
        }
    }
    let old_norm = source_base
        .filter(|p| !p.as_os_str().is_empty())
        .map(normalize_path);

    let Some(target_base) = target_base else {
        // 目标未保存：不复制文件；暂存图片注册新 token、相对引用改绝对路径，其余保持原样。
        let mut mapping = HashMap::new();
        for src in srcs {
            if is_pending_image(&src) {
                if let Some((bytes, mime)) = pending_image_bytes(&src) {
                    let name = pending_image_name(&src)
                        .unwrap_or_else(|| format!("image.{}", ext_from_mime(&mime)));
                    let new_token = register_pending_image(&name, bytes);
                    if new_token != src {
                        mapping.insert(src, new_token);
                    }
                    report.reused += 1;
                } else {
                    report.missing.push(src);
                }
                continue;
            }
            if is_remote_src(&src) || is_data_src(&src) {
                continue;
            }
            let Some(old_path) = resolve_local_src(&src, old_norm.as_deref()) else {
                continue;
            };
            if !old_path.is_file() {
                report.missing.push(src);
                continue;
            }
            let src_is_rel =
                !Path::new(&src).is_absolute() && !src.to_ascii_lowercase().starts_with("file://");
            if src_is_rel {
                let abs = old_path.display().to_string();
                if abs != src.trim() {
                    mapping.insert(src, abs);
                }
            }
            report.reused += 1;
        }
        return Ok((mapping, report));
    };

    let new_base = if target_base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        target_base
    };
    let new_norm = normalize_path(new_base);
    let images_dir = new_norm.join("images");
    let mut mapping: HashMap<String, String> = HashMap::new();

    // 1) 暂存图片写入目标 images/（不消费源 token；同名不覆盖）。
    for src in &srcs {
        if !is_pending_image(src) {
            continue;
        }
        let Some((bytes, mime)) = pending_image_bytes(src) else {
            report.missing.push(src.clone());
            continue;
        };
        let name =
            pending_image_name(src).unwrap_or_else(|| format!("image.{}", ext_from_mime(&mime)));
        if let Err(e) = std::fs::create_dir_all(&images_dir) {
            rollback(&created);
            return Err(format!(
                "无法创建图片目录 {}：{e}（已回滚本次复制的文件）",
                images_dir.display()
            ));
        }
        let file_name = unique_image_name(&images_dir, &name);
        let dest = images_dir.join(&file_name);
        if let Err(e) = std::fs::write(&dest, &bytes) {
            rollback(&created);
            return Err(format!(
                "写入待保存图片 {} 失败：{e}（已回滚本次复制的文件）",
                dest.display()
            ));
        }
        created.push(dest);
        report.copied += 1;
        mapping.insert(src.clone(), format!("images/{file_name}"));
    }

    // 2) 仅当目标目录与源目录不同才迁移已有本地资源（与 prepare_save_resources 一致）。
    let different_dir = old_norm.as_deref() != Some(new_norm.as_path());
    if different_dir {
        for src in &srcs {
            if is_pending_image(src)
                || is_remote_src(src)
                || is_data_src(src)
                || mapping.values().any(|v| v == src)
            {
                continue;
            }
            let Some(old_path) = resolve_local_src(src, old_norm.as_deref()) else {
                continue;
            };
            if !old_path.is_file() {
                report.missing.push(src.clone());
                continue;
            }
            let file_name = old_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png");
            let inside_rel = old_norm
                .as_deref()
                .and_then(|base| relative_inside(base, &old_path))
                .filter(|rel| !rel.as_os_str().is_empty());
            if let Some(rel) = inside_rel {
                let rel_slash = path_to_slash(&rel);
                if rel_slash.is_empty() {
                    report.missing.push(src.clone());
                    continue;
                }
                let dest = new_norm.join(&rel);
                let src_is_rel = !Path::new(src).is_absolute()
                    && !src.to_ascii_lowercase().starts_with("file://");
                if normalize_path(&dest) == normalize_path(&old_path) {
                    report.reused += 1;
                    continue;
                }
                if dest.exists() {
                    if read_same_file(&old_path, &dest) {
                        report.reused += 1;
                        if !src_is_rel {
                            mapping.insert(src.clone(), rel_slash);
                        }
                        continue;
                    }
                    let parent = dest.parent().unwrap_or(&new_norm);
                    let unique = unique_image_name(parent, file_name);
                    let new_dest = parent.join(&unique);
                    if new_dest.exists() {
                        report.reused += 1;
                    } else {
                        if let Err(e) = copy_into(&old_path, &new_dest) {
                            rollback(&created);
                            return Err(format!("{e}（已回滚本次复制的文件）"));
                        }
                        created.push(new_dest);
                        report.copied += 1;
                    }
                    let rel_parent = rel.parent().map(path_to_slash).unwrap_or_default();
                    let new_rel = if rel_parent.is_empty() {
                        unique
                    } else {
                        format!("{rel_parent}/{unique}")
                    };
                    mapping.insert(src.clone(), new_rel);
                } else {
                    if let Err(e) = copy_into(&old_path, &dest) {
                        rollback(&created);
                        return Err(format!("{e}（已回滚本次复制的文件）"));
                    }
                    created.push(dest);
                    report.copied += 1;
                    if !src_is_rel || rel_slash != src.trim() {
                        mapping.insert(src.clone(), rel_slash);
                    }
                }
            } else {
                // 源目录之外（绝对路径/外部资源）：复制进目标 images/ 并改写为相对路径。
                if let Err(e) = std::fs::create_dir_all(&images_dir) {
                    rollback(&created);
                    return Err(format!(
                        "无法创建图片目录 {}：{e}（已回滚本次复制的文件）",
                        images_dir.display()
                    ));
                }
                let unique = unique_image_name(&images_dir, file_name);
                let dest = images_dir.join(&unique);
                if dest.exists() && read_same_file(&old_path, &dest) {
                    report.reused += 1;
                } else if dest.exists() {
                    let unique2 = unique_image_name(&images_dir, file_name);
                    let dest2 = images_dir.join(&unique2);
                    if dest2.exists() && read_same_file(&old_path, &dest2) {
                        report.reused += 1;
                    } else {
                        if let Err(e) = copy_into(&old_path, &dest2) {
                            rollback(&created);
                            return Err(format!("{e}（已回滚本次复制的文件）"));
                        }
                        created.push(dest2);
                        report.copied += 1;
                    }
                    mapping.insert(src.clone(), format!("images/{unique2}"));
                    continue;
                } else {
                    if let Err(e) = copy_into(&old_path, &dest) {
                        rollback(&created);
                        return Err(format!("{e}（已回滚本次复制的文件）"));
                    }
                    created.push(dest);
                    report.copied += 1;
                }
                mapping.insert(src.clone(), format!("images/{unique}"));
            }
        }
    }
    Ok((mapping, report))
}

// ---------------------------------------------------------------------------
// 未引用图片清理（预览 + 移入备份）
// ---------------------------------------------------------------------------

/// 未引用资源文件条目（仅 `<地图目录>/images/` 内的普通文件）。
#[derive(Clone, Debug)]
pub struct UnusedFile {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

fn images_dir_of(base_dir: &Path) -> PathBuf {
    let base = if base_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        base_dir
    };
    base.join("images")
}

/// 扫描 `<地图目录>/images/` 中未被任何节点富文本/备注引用的文件。
///
/// 只检查 `images/` 下的直接普通文件；不会访问或清理地图目录之外的外部原件。
pub fn scan_unused_images(map: &MindMap, base_dir: &Path) -> Result<Vec<UnusedFile>, String> {
    let images_dir = images_dir_of(base_dir);
    let Ok(read_dir) = std::fs::read_dir(&images_dir) else {
        return Ok(Vec::new());
    };
    let mut referenced: HashSet<PathBuf> = HashSet::new();
    for src in collect_image_srcs(map) {
        if let Some(path) = resolve_local_src(&src, Some(base_dir)) {
            referenced.insert(normalize_path(&path));
        }
    }
    let mut out = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if referenced.contains(&normalize_path(&path)) {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        out.push(UnusedFile {
            path,
            name,
            size: meta.len(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// 把扫描到的未引用文件移入 `backup_dir`（不永久删除；不触碰外部原件）。
///
/// 返回 `(原路径, 备份路径)` 列表。
pub fn cleanup_unused_images(
    map: &MindMap,
    base_dir: &Path,
    backup_dir: &Path,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let files = scan_unused_images(map, base_dir)?;
    if files.is_empty() {
        return Ok(Vec::new());
    }
    std::fs::create_dir_all(backup_dir)
        .map_err(|e| format!("无法创建备份目录 {}：{e}", backup_dir.display()))?;
    let mut moved = Vec::new();
    for file in files {
        let name = sanitize_file_name(&file.name, "png");
        let mut dest = backup_dir.join(&name);
        let p = Path::new(&name);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("png");
        let mut i = 1usize;
        while dest.exists() {
            dest = backup_dir.join(format!("{stem}-{i}.{ext}"));
            i += 1;
        }
        if std::fs::rename(&file.path, &dest).is_err() {
            // 跨卷等情况：复制后移除（仅针对已确认位于 images/ 内的文件）。
            std::fs::copy(&file.path, &dest)
                .map_err(|e| format!("备份未引用图片 {} 失败：{e}", file.path.display()))?;
            std::fs::remove_file(&file.path)
                .map_err(|e| format!("清理未引用图片 {} 失败：{e}", file.path.display()))?;
        }
        moved.push((file.path, dest));
    }
    Ok(moved)
}

// ---------------------------------------------------------------------------
// ZIP 打包与解包
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn zip_entry_name(name: &str) -> Result<String, String> {
    let normalized = name.replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.contains(':')
        || normalized.contains('\0')
    {
        return Err(format!("非法的压缩包条目路径：{name}"));
    }
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(format!("非法的压缩包条目路径：{name}"));
    }
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." {
            return Err(format!("压缩包条目路径越界：{name}"));
        }
    }
    Ok(trimmed.to_string())
}

fn zip_write_entries(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    // 使用 Deflate（纯 Rust miniz_oxide 后端），不可压缩时回退为 Stored。
    const DOS_TIME: u16 = 0;
    const DOS_DATE: u16 = 0x0021; // 1980-01-01
    const FLAG_UTF8: u16 = 0x0800;
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in entries {
        // 写入端不校验路径（打包流程只传入内部生成的相对路径）；
        // 读取/解包端会拒绝绝对路径、盘符与 `..`，确保恶意压缩包无法写出目标目录。
        let name = name.replace('\\', "/");
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        let compressed = encoder
            .write_all(data)
            .and_then(|_| encoder.finish())
            .map_err(|e| format!("压缩 ZIP 条目 {name} 失败：{e}"))?;
        let use_deflate = !compressed.is_empty() && compressed.len() < data.len();
        let (method, payload): (u16, &[u8]) = if use_deflate {
            (8, &compressed)
        } else {
            (0, data)
        };
        let offset = out.len() as u32;
        // 本地文件头
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&FLAG_UTF8.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&DOS_TIME.to_le_bytes());
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);
        // 中央目录项
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&FLAG_UTF8.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&DOS_TIME.to_le_bytes());
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let count = entries.len() as u16;
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

fn u16_at(bytes: &[u8], off: usize) -> Option<u16> {
    let s = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(bytes: &[u8], off: usize) -> Option<u32> {
    let s = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// T31 资源 ZIP 解包安全上限：防止恶意 deflate 压缩炸弹耗尽内存。
const MAX_ZIP_ENTRIES: usize = 10_000;
const MAX_ZIP_ENTRY_BYTES: usize = 64 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: usize = 256 * 1024 * 1024;

fn zip_read_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if bytes.len() < 22 {
        return Err("不是有效的 ZIP 文件（过短）".to_string());
    }
    // 从尾部查找 EOCD（允许最多 65535 字节注释）。
    let min_pos = bytes.len().saturating_sub(22 + 65535);
    let mut eocd = None;
    let mut pos = bytes.len() - 22;
    loop {
        if u32_at(bytes, pos) == Some(0x0605_4b50) {
            eocd = Some(pos);
            break;
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    let eocd = eocd.ok_or_else(|| "不是有效的 ZIP 文件（找不到中央目录）".to_string())?;
    let total = u16_at(bytes, eocd + 10).ok_or("ZIP 目录损坏")? as usize;
    let cd_size = u32_at(bytes, eocd + 12).ok_or("ZIP 目录损坏")? as usize;
    let cd_offset = u32_at(bytes, eocd + 16).ok_or("ZIP 目录损坏")? as usize;
    if total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return Err("暂不支持 ZIP64 压缩包".to_string());
    }
    if total > MAX_ZIP_ENTRIES {
        return Err(format!(
            "ZIP 条目数过多（{total}，超过上限 {MAX_ZIP_ENTRIES}）"
        ));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| "ZIP 目录偏移非法".to_string())?;
    if cd_end > bytes.len() {
        return Err("ZIP 中央目录越界".to_string());
    }
    let mut entries = Vec::with_capacity(total);
    let mut total_uncomp: usize = 0;
    let mut p = cd_offset;
    for _ in 0..total {
        if p.checked_add(46).is_none_or(|end| end > cd_end) {
            return Err("ZIP 中央目录项越界".to_string());
        }
        if u32_at(bytes, p) != Some(0x0201_4b50) {
            return Err("ZIP 中央目录项损坏".to_string());
        }
        let flags = u16_at(bytes, p + 8).ok_or("ZIP 条目损坏")?;
        let method = u16_at(bytes, p + 10).ok_or("ZIP 条目损坏")?;
        let crc = u32_at(bytes, p + 16).ok_or("ZIP 条目损坏")?;
        let comp_size = u32_at(bytes, p + 20).ok_or("ZIP 条目损坏")? as usize;
        let uncomp_size = u32_at(bytes, p + 24).ok_or("ZIP 条目损坏")? as usize;
        let name_len = u16_at(bytes, p + 28).ok_or("ZIP 条目损坏")? as usize;
        let extra_len = u16_at(bytes, p + 30).ok_or("ZIP 条目损坏")? as usize;
        let comment_len = u16_at(bytes, p + 32).ok_or("ZIP 条目损坏")? as usize;
        let local_off = u32_at(bytes, p + 42).ok_or("ZIP 条目损坏")? as usize;
        if flags & 0x0001 != 0 {
            return Err("不支持加密的 ZIP 压缩包".to_string());
        }
        let name_end = p
            .checked_add(46)
            .and_then(|v| v.checked_add(name_len))
            .filter(|&end| end <= cd_end)
            .ok_or("ZIP 条目名称越界")?;
        let name = String::from_utf8_lossy(&bytes[p + 46..name_end]).into_owned();
        let next_p = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .filter(|&end| end <= cd_end)
            .ok_or("ZIP 中央目录项长度越界")?;
        p = next_p;
        if uncomp_size > MAX_ZIP_ENTRY_BYTES {
            return Err(format!(
                "ZIP 条目 {name} 解压大小超过上限（{uncomp_size} > {MAX_ZIP_ENTRY_BYTES} 字节）"
            ));
        }
        if total_uncomp
            .checked_add(uncomp_size)
            .is_none_or(|sum| sum > MAX_ZIP_TOTAL_BYTES)
        {
            return Err(format!(
                "ZIP 解压总大小超过上限（{MAX_ZIP_TOTAL_BYTES} 字节）"
            ));
        }
        if u32_at(bytes, local_off) != Some(0x0403_4b50) {
            return Err(format!("ZIP 条目 {name} 的本地文件头损坏"));
        }
        let l_name_len = u16_at(bytes, local_off + 26).ok_or("ZIP 条目损坏")? as usize;
        let l_extra_len = u16_at(bytes, local_off + 28).ok_or("ZIP 条目损坏")? as usize;
        let data_start = local_off
            .checked_add(30)
            .and_then(|v| v.checked_add(l_name_len))
            .and_then(|v| v.checked_add(l_extra_len))
            .ok_or("ZIP 条目偏移非法")?;
        let data_end = data_start
            .checked_add(comp_size)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| format!("ZIP 条目 {name} 数据越界"))?;
        let comp = &bytes[data_start..data_end];
        let data = match method {
            0 => {
                if comp_size != uncomp_size {
                    return Err(format!("ZIP 条目 {name} 存储大小与声明不一致"));
                }
                comp.to_vec()
            }
            8 => {
                // 限制实际读取字节不超过声明长度（且不超过单条目上限），防止 deflate 压缩炸弹 OOM。
                let read_cap = (uncomp_size as u64).min(MAX_ZIP_ENTRY_BYTES as u64) + 1;
                let mut decoder = DeflateDecoder::new(comp).take(read_cap);
                let mut out = Vec::with_capacity(uncomp_size.min(16 * 1024 * 1024));
                decoder
                    .read_to_end(&mut out)
                    .map_err(|e| format!("解压 ZIP 条目 {name} 失败：{e}"))?;
                if out.len() > MAX_ZIP_ENTRY_BYTES {
                    return Err(format!(
                        "ZIP 条目 {name} 解压大小超过上限（{MAX_ZIP_ENTRY_BYTES} 字节）"
                    ));
                }
                out
            }
            other => return Err(format!("不支持的 ZIP 压缩方式 {other}（条目 {name}）")),
        };
        if data.len() != uncomp_size {
            return Err(format!("ZIP 条目 {name} 解压后大小不一致"));
        }
        if crc32(&data) != crc {
            return Err(format!("ZIP 条目 {name} CRC 校验失败"));
        }
        total_uncomp += data.len();
        entries.push((name, data));
    }
    Ok(entries)
}

fn collect_files_recursive(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_files_recursive(root, &path, out);
        } else if meta.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push((path_to_slash(rel), path));
            }
        }
    }
}

/// ZIP 打包结果摘要。
#[derive(Clone, Debug, Default)]
pub struct PackResult {
    pub entry_count: usize,
    pub bytes: usize,
    /// 打包前已缺失、未能纳入压缩包的图片/图标引用
    pub missing: Vec<String>,
}

/// 把当前地图及其引用资源打包为 ZIP 字节（不修改当前文档，不消费内存暂存图片）。
///
/// ZIP 内 `.mm` 使用相对图片路径；解压到任意目录后可离线打开。
pub fn pack_map_zip(
    map: &MindMap,
    old_base: Option<&Path>,
    archive_mm_name: &str,
) -> Result<(Vec<u8>, PackResult), String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // 优先系统临时目录；在受限环境中回退到工作目录/target，避免打包因临时目录权限失败。
    let mut tmp = PathBuf::new();
    let mut last_err = String::new();
    for root in [
        std::env::temp_dir(),
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("target"),
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    ] {
        let candidate = root.join(format!("freemind-rs-pack-{}-{ts}", std::process::id()));
        match std::fs::create_dir_all(&candidate) {
            Ok(()) => {
                tmp = candidate;
                break;
            }
            Err(e) => last_err = format!("{}：{e}", candidate.display()),
        }
    }
    if tmp.as_os_str().is_empty() {
        return Err(format!("无法创建打包临时目录（{last_err}）"));
    }
    let result = (|| -> Result<(Vec<u8>, PackResult), String> {
        let mut clone = map.clone();
        let (report, _) = prepare_save_resources(&mut clone, old_base, &tmp, false)?;
        let xml = mm::to_xml(&clone).map_err(|e| format!("序列化地图失败：{e}"))?;
        let mm_name = sanitize_file_name(archive_mm_name, "mm");
        let mm_name = if mm_name.to_ascii_lowercase().ends_with(".mm") {
            mm_name
        } else {
            format!("{mm_name}.mm")
        };
        std::fs::write(tmp.join(&mm_name), xml.as_bytes())
            .map_err(|e| format!("写入打包地图失败：{e}"))?;
        let mut files = Vec::new();
        collect_files_recursive(&tmp, &tmp, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut entries = Vec::with_capacity(files.len());
        for (name, path) in files {
            let data = std::fs::read(&path)
                .map_err(|e| format!("读取打包资源 {} 失败：{e}", path.display()))?;
            entries.push((name, data));
        }
        let bytes = zip_write_entries(&entries)?;
        // T37：自定义图标缺失也列入未纳入项（不阻止打包）。
        let mut missing = report.missing;
        missing.extend(report.icons_missing);
        let summary = PackResult {
            entry_count: entries.len(),
            bytes: bytes.len(),
            missing,
        };
        Ok((bytes, summary))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

/// ZIP 解包结果。
#[derive(Clone, Debug, Default)]
pub struct UnpackResult {
    pub files: Vec<String>,
    pub mm_files: Vec<String>,
}

/// 把 ZIP 字节安全解包到 `dest_dir`（不覆盖已有文件，拒绝绝对路径/`..`/盘符路径）。
pub fn unpack_zip_bytes(bytes: &[u8], dest_dir: &Path) -> Result<UnpackResult, String> {
    let entries = zip_read_entries(bytes)?;
    // 先整体校验并检查冲突，任何非法条目都不写入文件。
    let mut planned: Vec<(String, PathBuf, &Vec<u8>, bool)> = Vec::new();
    for (name, data) in &entries {
        let is_dir = name.ends_with('/') || name.ends_with('\\');
        let safe = zip_entry_name(name)?;
        let rel = PathBuf::from(&safe);
        let dest = dest_dir.join(&rel);
        if !is_dir && dest.exists() {
            return Err(format!("目标文件已存在，拒绝覆盖：{}", dest.display()));
        }
        planned.push((safe, dest, data, is_dir));
    }
    let mut result = UnpackResult::default();
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("无法创建解包目录 {}：{e}", dest_dir.display()))?;
    for (safe, dest, data, is_dir) in planned {
        if is_dir {
            std::fs::create_dir_all(&dest)
                .map_err(|e| format!("创建目录 {} 失败：{e}", dest.display()))?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录 {} 失败：{e}", parent.display()))?;
        }
        std::fs::write(&dest, data)
            .map_err(|e| format!("写入解包文件 {} 失败：{e}", dest.display()))?;
        if safe.to_ascii_lowercase().ends_with(".mm") {
            result.mm_files.push(safe.clone());
        }
        result.files.push(safe);
    }
    result.mm_files.sort();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MindMap;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("media-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn 扫描并重写img的src属性() {
        let html = r##"<html><body><!-- <img src="skip.png"> --><p><img src='a.png' width="10"/><IMG SRC="b&amp;c.png"></p><img src="a.png"><img data-src="x.png"></body></html>"##;
        let srcs = html_image_srcs(html);
        assert_eq!(srcs, vec!["a.png", "b&c.png"]);
        let mut map = HashMap::new();
        map.insert("a.png".to_string(), "images/a.png".to_string());
        map.insert("b&c.png".to_string(), "images/bc.png".to_string());
        let (out, n) = rewrite_html_image_srcs(html, &map);
        assert_eq!(n, 3);
        assert!(out.contains(r#"src='images/a.png'"#));
        assert!(out.contains(r#"SRC="images/bc.png""#));
        assert!(out.contains(r#"<img src="images/a.png">"#));
        assert!(out.contains("data-src=\"x.png\""));
        // 未命中的地址保持原样
        let (same, n) = rewrite_html_image_srcs(r#"<img src="other.png">"#, &map);
        assert_eq!(n, 0);
        assert_eq!(same, r#"<img src="other.png">"#);
    }

    #[test]
    fn 粘贴优先级文字优先于图片() {
        assert_eq!(choose_clipboard_paste(Some("文字"), true), "text");
        assert_eq!(choose_clipboard_paste(Some("  "), true), "image");
        assert_eq!(choose_clipboard_paste(None, true), "image");
        assert_eq!(choose_clipboard_paste(None, false), "text");
        assert_eq!(choose_clipboard_paste(Some(""), false), "text");
    }

    #[test]
    fn 未命名暂存图片保存后生成相对路径且不覆盖同名() {
        let dir = temp_dir("pending-save");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(&map_dir).unwrap();
        // 目标 images 已有同名文件：保存时不得覆盖。
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        std::fs::write(map_dir.join("images/photo.png"), b"OLD").unwrap();
        let mut map = MindMap::with_root_text("根");
        let bytes = png_bytes(4, 3);
        let token = register_pending_image("photo.png", bytes.clone());
        assert!(is_pending_image(&token));
        assert!(pending_image_bytes(&token).is_some());
        map.root.rich_html = Some(format!(
            r#"<html><head></head><body><p>图</p><img src="{token}" width="4" height="3"/></body></html>"#
        ));
        let mapping = finalize_pending_images(&mut map, &map_dir, true).unwrap();
        assert_eq!(mapping.len(), 1);
        let rel = mapping.get(&token).cloned().unwrap();
        assert_eq!(rel, "images/photo-1.png");
        assert_eq!(
            std::fs::read(map_dir.join("images/photo.png")).unwrap(),
            b"OLD"
        );
        assert_eq!(std::fs::read(map_dir.join(&rel)).unwrap(), bytes);
        assert!(!map.root.rich_html.as_deref().unwrap().contains(&token));
        assert!(map
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains("src=\"images/photo-1.png\""));
        // 已消费：内存暂存释放
        assert!(pending_image_bytes(&token).is_none());
        // 同一份已被消费，再保存不会重复复制
        let again = finalize_pending_images(&mut map, &map_dir, true).unwrap();
        assert!(again.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 暂存图片列表归类与大小() {
        let dir = temp_dir("resources");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        let img = png_bytes(2, 2);
        std::fs::write(map_dir.join("images/a.png"), &img).unwrap();
        let token = register_pending_image("shot.png", img.clone());
        let mut map = MindMap::with_root_text("根");
        map.root.rich_html = Some(format!(
            r#"<html><body><img src="images/a.png"/><img src="{token}"/><img src="images/missing.png"/><img src="https://example.com/x.png"/><img src="data:image/png;base64,AAAA"/></body></html>"#
        ));
        map.root.note_html =
            Some(r#"<html><body><p><img src="images/a.png"/></p></body></html>"#.into());
        let entries = collect_resources(&map, Some(&map_dir));
        let find = |src: &str| entries.iter().find(|e| e.src == src).unwrap();
        assert_eq!(find("images/a.png").kind, ResourceKind::Local);
        assert_eq!(find("images/a.png").references, 2);
        assert_eq!(find("images/a.png").size, Some(img.len() as u64));
        assert_eq!(find(&token).kind, ResourceKind::Pending);
        assert_eq!(find("images/missing.png").kind, ResourceKind::Missing);
        assert_eq!(find("https://example.com/x.png").kind, ResourceKind::Remote);
        assert_eq!(
            find("data:image/png;base64,AAAA").kind,
            ResourceKind::DataUri
        );
        assert!(!find("https://example.com/x.png").kind.previewable());
        remove_pending_image(&token);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 另存迁移复制资源并保留原文件与目标同名文件() {
        let dir = temp_dir("migrate");
        let old_dir = dir.join("old");
        let new_dir = dir.join("new");
        std::fs::create_dir_all(old_dir.join("images")).unwrap();
        std::fs::create_dir_all(new_dir.join("images")).unwrap();
        let img_a = png_bytes(5, 4);
        let img_ext = png_bytes(3, 3);
        std::fs::write(old_dir.join("images/a.png"), &img_a).unwrap();
        let external = dir.join("external.png");
        std::fs::write(&external, &img_ext).unwrap();
        // 目标目录已有同名但不同的文件：迁移不得覆盖。
        std::fs::write(new_dir.join("images/a.png"), b"KEEP").unwrap();
        let mut map = MindMap::with_root_text("根");
        map.root.rich_html = Some(format!(
            r#"<html><body><img src="images/a.png"/><img src="{}"/><img src="images/gone.png"/></body></html>"#,
            external.display()
        ));
        let (report, _mapping) =
            prepare_save_resources(&mut map, Some(&old_dir), &new_dir, true).unwrap();
        assert_eq!(report.copied, 2);
        assert_eq!(report.missing, vec!["images/gone.png".to_string()]);
        // 目标同名文件未覆盖，新文件使用不冲突名称
        assert_eq!(
            std::fs::read(new_dir.join("images/a.png")).unwrap(),
            b"KEEP"
        );
        assert_eq!(
            std::fs::read(new_dir.join("images/a-1.png")).unwrap(),
            img_a
        );
        // 外部原件被复制进 images/ 且地图改写为相对路径；外部原件保留
        let html = map.root.rich_html.as_deref().unwrap();
        assert!(html.contains(r#"src="images/a-1.png""#));
        assert!(external.is_file());
        assert!(old_dir.join("images/a.png").is_file());
        let refs = collect_image_srcs(&map);
        assert!(refs
            .iter()
            .any(|s| s.starts_with("images/") && s.ends_with(".png") && *s != "images/a-1.png"));
        assert!(!refs.iter().any(|s| s == &external.display().to_string()));
        assert!(refs.iter().any(|s| s == "images/gone.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 移动目录后相对路径离线可用() {
        let dir = temp_dir("move");
        let old_dir = dir.join("old");
        let moved_dir = dir.join("moved");
        std::fs::create_dir_all(old_dir.join("images")).unwrap();
        let img = png_bytes(7, 2);
        std::fs::write(old_dir.join("images/pic.png"), &img).unwrap();
        let mut map = MindMap::with_root_text("根");
        map.root.rich_html =
            Some(r#"<html><body><img src="images/pic.png"/></body></html>"#.into());
        // 保存并重开（用 XML 往返模拟）
        let xml = mm::to_xml(&map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        // 整体移动目录并删除旧目录
        std::fs::rename(&old_dir, &moved_dir).unwrap();
        let refs = collect_image_srcs(&reopened);
        assert_eq!(refs, vec!["images/pic.png"]);
        let resolved = resolve_local_src(&refs[0], Some(&moved_dir)).unwrap();
        assert_eq!(std::fs::read(&resolved).unwrap(), img);
        let resources = collect_resources(&reopened, Some(&moved_dir));
        assert_eq!(resources[0].kind, ResourceKind::Local);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 清理仅预览并移走未引用文件不删外部原件() {
        let dir = temp_dir("cleanup");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        std::fs::write(map_dir.join("images/used.png"), b"USED").unwrap();
        std::fs::write(map_dir.join("images/unused.png"), b"UNUSED").unwrap();
        let external = dir.join("outside.png");
        std::fs::write(&external, b"EXTERNAL").unwrap();
        let mut map = MindMap::with_root_text("根");
        map.root.rich_html = Some(format!(
            r#"<html><body><img src="images/used.png"/><img src="{}"/></body></html>"#,
            external.display()
        ));
        // 预览阶段不删除任何文件
        let unused = scan_unused_images(&map, &map_dir).unwrap();
        assert_eq!(unused.len(), 1);
        assert_eq!(unused[0].name, "unused.png");
        assert!(map_dir.join("images/unused.png").exists());
        let backup = dir.join("backup");
        let moved = cleanup_unused_images(&map, &map_dir, &backup).unwrap();
        assert_eq!(moved.len(), 1);
        assert!(!map_dir.join("images/unused.png").exists());
        assert_eq!(std::fs::read(backup.join("unused.png")).unwrap(), b"UNUSED");
        // 被引用图片与外部原件保持不动
        assert!(map_dir.join("images/used.png").exists());
        assert_eq!(std::fs::read(&external).unwrap(), b"EXTERNAL");
        assert!(dir.join("map").join("images").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip打包解包往返且拒绝路径越界() {
        let dir = temp_dir("zip");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        let img = png_bytes(6, 6);
        std::fs::write(map_dir.join("images/图.png"), &img).unwrap();
        let mut map = MindMap::with_root_text("根");
        map.root.rich_html = Some(r#"<html><body><img src="images/图.png"/></body></html>"#.into());
        let token = register_pending_image("shot.png", png_bytes(2, 2));
        map.root.note_html = Some(format!(r#"<html><body><img src="{token}"/></body></html>"#));
        let (bytes, summary) = pack_map_zip(&map, Some(&map_dir), "思维导图.mm").unwrap();
        assert_eq!(summary.entry_count, 3);
        assert!(summary.missing.is_empty());
        // 打包不消费原未命名文档的暂存图片
        assert!(pending_image_bytes(&token).is_some());
        // 写入 target 便于外部工具检查（可被系统解压工具打开）
        let artifact = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("media-zip-check.zip");
        std::fs::write(&artifact, &bytes).unwrap();
        // 解包到新目录
        let out = dir.join("unpacked");
        let res = unpack_zip_bytes(&bytes, &out).unwrap();
        assert!(res.files.iter().any(|f| f == "思维导图.mm"));
        assert!(res.files.iter().any(|f| f == "images/图.png"));
        assert_eq!(res.mm_files, vec!["思维导图.mm".to_string()]);
        assert_eq!(std::fs::read(out.join("images/图.png")).unwrap(), img);
        let extracted = mm::parse(&std::fs::read(out.join("思维导图.mm")).unwrap()).unwrap();
        let refs = collect_image_srcs(&extracted);
        assert!(refs.contains(&"images/图.png".to_string()));
        assert!(
            refs.iter().all(|s| !is_pending_image(s)),
            "打包内地图不应残留暂存引用"
        );
        // 再次解包到同一目录：不覆盖已有文件
        assert!(unpack_zip_bytes(&bytes, &out).is_err());
        // 路径越界条目被拒绝，且不会写出目录外文件
        let evil_dir = dir.join("evil");
        let evil = zip_write_entries(&[
            ("../evil.txt".to_string(), b"bad".to_vec()),
            ("C:/evil2.txt".to_string(), b"bad".to_vec()),
        ])
        .unwrap();
        assert!(unpack_zip_bytes(&evil, &evil_dir).is_err());
        assert!(!evil_dir.exists() || !evil_dir.join("../evil.txt").exists());
        assert!(!dir.join("evil.txt").exists());
        remove_pending_image(&token);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip可解压系统常见deflate且校验crc() {
        // 人工构造 Deflate 压缩的条目（文本）并验证往返。
        let data = b"hello zip deflate hello zip deflate".to_vec();
        let entries = vec![("notes/a.txt".to_string(), data.clone())];
        let bytes = zip_write_entries(&entries).unwrap();
        let read = zip_read_entries(&bytes).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].0, "notes/a.txt");
        assert_eq!(read[0].1, data);
        // 破坏数据后 CRC/解压应失败
        let mut bad = bytes.clone();
        let name_len = u16_at(&bad, 26).unwrap() as usize;
        let extra_len = u16_at(&bad, 28).unwrap() as usize;
        let data_start = 30 + name_len + extra_len;
        bad[data_start] ^= 0xFF;
        assert!(zip_read_entries(&bad).is_err());
    }

    #[test]
    fn percent_decode面对中文与非法百分号不panic() {
        assert_eq!(percent_decode("100%测试.png"), "100%测试.png");
        assert_eq!(percent_decode("图%中%20文%E4%B8%AD.png"), "图%中 文中.png");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("%2"), "%2");
        assert_eq!(percent_decode("a%ZZb"), "a%ZZb");
        let resolved = resolve_local_src("100%测试.png", Some(Path::new("D:/docs")));
        assert!(resolved.is_some());
    }

    #[test]
    fn zip解压拦截超限声明与deflate伪造大小炸弹() {
        // 构造一个实际解压 4096 字节全 0 的 deflate ZIP，再分别篡改中央目录声明大小。
        let payload = vec![0u8; 4096];
        let valid = zip_write_entries(&[("bomb.bin".to_string(), payload)]).unwrap();
        assert_eq!(zip_read_entries(&valid).unwrap().len(), 1);

        // 找到中央目录条目头（0x02014b50）。
        let cd_pos = valid
            .windows(4)
            .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
            .unwrap();

        // 场景 1：声明的解压大小超过单条目上限（MAX_ZIP_ENTRY_BYTES + 1）。
        let mut over_limit = valid.clone();
        let huge = (MAX_ZIP_ENTRY_BYTES as u32) + 1;
        over_limit[cd_pos + 24..cd_pos + 28].copy_from_slice(&huge.to_le_bytes());
        let err = zip_read_entries(&over_limit).unwrap_err();
        assert!(err.contains("超过上限"), "意外错误：{err}");

        // 场景 2：伪造极小声明尺寸（16 字节），实际 deflate 流试图展开 4096 字节。
        let mut fake_small = valid;
        fake_small[cd_pos + 24..cd_pos + 28].copy_from_slice(&16u32.to_le_bytes());
        let err = zip_read_entries(&fake_small).unwrap_err();
        assert!(err.contains("大小不一致"), "意外错误：{err}");
    }
}
