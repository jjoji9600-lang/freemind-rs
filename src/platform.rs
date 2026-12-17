//! 平台相关适配：文件选择对话框封装与 Android 系统栏安全区留白。
//!
//! 桌面文件对话框使用 `rfd`；Android 上 `rfd` 没有后端，因此先返回 `None`，待接入
//! Storage Access Framework（SAF）/JNI 桥接后再替换实现。Android 安全区由 Java
//! `MainActivity.onApplyWindowInsets` 经 JNI 传入，供顶部/底部面板避让系统栏。

use std::path::{Path, PathBuf};

#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicI32, Ordering};

/// Android 系统栏/挖孔留白，单位：egui 逻辑点。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SafeAreaInsets {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
}

#[cfg(target_os = "android")]
static SAFE_AREA_LEFT_PX: AtomicI32 = AtomicI32::new(0);
#[cfg(target_os = "android")]
static SAFE_AREA_TOP_PX: AtomicI32 = AtomicI32::new(0);
#[cfg(target_os = "android")]
static SAFE_AREA_RIGHT_PX: AtomicI32 = AtomicI32::new(0);
#[cfg(target_os = "android")]
static SAFE_AREA_BOTTOM_PX: AtomicI32 = AtomicI32::new(0);

/// Java 侧 `MainActivity.onApplyWindowInsets` 通过 JNI 调用。
///
/// 传入的 `systemBars | displayCutout` 留白为物理像素；UI 线程每帧读取并换算为逻辑点。
#[cfg(target_os = "android")]
pub(crate) fn set_android_safe_area_px(left: i32, top: i32, right: i32, bottom: i32) {
    SAFE_AREA_LEFT_PX.store(left, Ordering::Relaxed);
    SAFE_AREA_TOP_PX.store(top, Ordering::Relaxed);
    SAFE_AREA_RIGHT_PX.store(right, Ordering::Relaxed);
    SAFE_AREA_BOTTOM_PX.store(bottom, Ordering::Relaxed);
}

/// 将物理像素留白换算为 egui 逻辑点；负值按 0 处理，非法缩放按 1 处理。
#[cfg(any(target_os = "android", test))]
fn insets_from_pixels(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    pixels_per_point: f32,
) -> SafeAreaInsets {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    SafeAreaInsets {
        left: left.max(0) as f32 / ppp,
        top: top.max(0) as f32 / ppp,
        right: right.max(0) as f32 / ppp,
        bottom: bottom.max(0) as f32 / ppp,
    }
}

/// 当前安全区留白（逻辑点）。桌面没有系统栏遮挡，恒为 0。
pub(crate) fn safe_area_insets(ctx: &egui::Context) -> SafeAreaInsets {
    #[cfg(target_os = "android")]
    {
        insets_from_pixels(
            SAFE_AREA_LEFT_PX.load(Ordering::Relaxed),
            SAFE_AREA_TOP_PX.load(Ordering::Relaxed),
            SAFE_AREA_RIGHT_PX.load(Ordering::Relaxed),
            SAFE_AREA_BOTTOM_PX.load(Ordering::Relaxed),
            ctx.pixels_per_point(),
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = ctx;
        SafeAreaInsets::default()
    }
}

/// 把安全区留白叠加到面板默认边框的内边距上。
///
/// 顶部面板只需要额外避开顶部系统栏，底部面板只需要额外避开底部手势区；
/// 左右挖孔留白对两者都生效。边框背景仍覆盖到屏幕边缘，因此系统栏区域有连续底色。
pub(crate) fn apply_safe_area(
    frame: &mut egui::Frame,
    insets: SafeAreaInsets,
    top_panel: bool,
    bottom_panel: bool,
) {
    fn to_margin(points: f32) -> i8 {
        if !points.is_finite() || points <= 0.0 {
            return 0;
        }
        points.round().min(i8::MAX as f32) as i8
    }

    frame.inner_margin.left = frame
        .inner_margin
        .left
        .saturating_add(to_margin(insets.left));
    frame.inner_margin.right = frame
        .inner_margin
        .right
        .saturating_add(to_margin(insets.right));
    if top_panel {
        frame.inner_margin.top = frame.inner_margin.top.saturating_add(to_margin(insets.top));
    }
    if bottom_panel {
        frame.inner_margin.bottom = frame
            .inner_margin
            .bottom
            .saturating_add(to_margin(insets.bottom));
    }
}

/// 选择要打开的文件。
#[cfg(not(target_os = "android"))]
pub fn pick_file(title: &str, exts: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(title, exts).pick_file()
}

/// Android 占位：文件选择器尚未接入。
#[cfg(target_os = "android")]
pub fn pick_file(_title: &str, _exts: &[&str]) -> Option<PathBuf> {
    None
}

/// 选择保存路径；`start_dir` 仅桌面支持，Android 忽略。
#[cfg(not(target_os = "android"))]
pub fn save_file(
    title: &str,
    exts: &[&str],
    default_name: &str,
    start_dir: Option<&Path>,
) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new()
        .add_filter(title, exts)
        .set_file_name(default_name);
    if let Some(dir) = start_dir {
        dlg = dlg.set_directory(dir);
    }
    dlg.save_file()
}

/// Android 占位：文件选择器尚未接入。
#[cfg(target_os = "android")]
pub fn save_file(
    _title: &str,
    _exts: &[&str],
    _default_name: &str,
    _start_dir: Option<&Path>,
) -> Option<PathBuf> {
    None
}

/// 选择目录（用于 ZIP 解包位置）。桌面使用 rfd；Android 暂未接入 SAF，返回 `None`。
#[cfg(not(target_os = "android"))]
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

/// Android 占位：目录选择器尚未接入。
#[cfg(target_os = "android")]
pub fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

/// 用系统默认程序打开本地文件或目录（T38）。
///
/// 只在用户明确确认打开外部资源后调用；只接受已存在资源的路径。
/// 桌面平台通过系统启动器异步打开（不等待退出）；Android 暂不支持。
pub fn open_local_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(crate::ui_fmt!("资源不存在：{}", path.display()));
    }
    #[cfg(target_os = "android")]
    {
        let _ = path;
        Err(crate::i18n::trc("当前平台暂不支持打开本地资源").to_string())
    }
    #[cfg(target_os = "windows")]
    {
        open_local_path_windows(path)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| crate::ui_fmt!("打开本地资源失败：{e}"))
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| crate::ui_fmt!("打开本地资源失败：{e}"))
    }
}

/// Windows 平台直接通过 `ShellExecuteW("open", path)` 打开本地文件或目录。
///
/// 相比 `cmd /C start`，直接调用 Shell API 不会触发 `cmd.exe` 对 `&` / `|` / `^` / `%VAR%`
/// 等 shell 元字符的二次解析（避免命令注入与含 `&` 目录打不开的问题），也不会闪烁控制台窗口。
#[cfg(target_os = "windows")]
fn open_local_path_windows(path: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> *mut core::ffi::c_void;
    }

    const SW_SHOWNORMAL: i32 = 1;
    /// ShellExecuteW 返回值大于 32 才算成功（其余为 SE_ERR_* 错误码）。
    const SHELL_EXECUTE_OK: isize = 32;

    fn encode_wide_checked(s: &OsStr) -> Result<Vec<u16>, String> {
        let mut out: Vec<u16> = s.encode_wide().collect();
        if out.contains(&0) {
            return Err("路径包含非法 NUL 字符".to_string());
        }
        out.push(0);
        Ok(out)
    }

    let op = encode_wide_checked(OsStr::new("open"))
        .map_err(|e| crate::ui_fmt!("打开本地资源失败：{e}"))?;
    let file = encode_wide_checked(path.as_os_str())
        .map_err(|e| crate::ui_fmt!("打开本地资源失败：{e}"))?;
    // SAFETY：`op` 与 `file` 均是以 NUL 结尾的有效 UTF-16 缓冲区，生命周期覆盖整个 FFI 调用。
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > SHELL_EXECUTE_OK {
        Ok(())
    } else {
        Err(crate::ui_fmt!(
            "打开本地资源失败：{}",
            format!("ShellExecute 错误码 {code}")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 安全区像素换算为逻辑点() {
        let insets = insets_from_pixels(30, 90, 0, 60, 3.0);
        assert_eq!(insets.left, 10.0);
        assert_eq!(insets.top, 30.0);
        assert_eq!(insets.right, 0.0);
        assert_eq!(insets.bottom, 20.0);

        // 负值应归零，非法缩放因子回退为 1，避免布局出现负边距或除零。
        let clamped = insets_from_pixels(-5, -1, -2, -3, 2.0);
        assert_eq!(clamped, SafeAreaInsets::default());
        let fallback = insets_from_pixels(10, 20, 30, 40, 0.0);
        assert_eq!(fallback.left, 10.0);
        assert_eq!(fallback.top, 20.0);
        assert_eq!(fallback.right, 30.0);
        assert_eq!(fallback.bottom, 40.0);
    }

    #[test]
    fn 面板边框叠加安全区留白() {
        let insets = SafeAreaInsets {
            left: 10.0,
            top: 20.0,
            right: 4.0,
            bottom: 16.0,
        };

        let mut top_frame = egui::Frame::side_top_panel(&egui::Style::default());
        apply_safe_area(&mut top_frame, insets, true, false);
        assert_eq!(top_frame.inner_margin.left, 18);
        assert_eq!(top_frame.inner_margin.right, 12);
        assert_eq!(top_frame.inner_margin.top, 22);
        assert_eq!(top_frame.inner_margin.bottom, 2);

        let mut bottom_frame = egui::Frame::side_top_panel(&egui::Style::default());
        apply_safe_area(&mut bottom_frame, insets, false, true);
        assert_eq!(bottom_frame.inner_margin.left, 18);
        assert_eq!(bottom_frame.inner_margin.right, 12);
        assert_eq!(bottom_frame.inner_margin.top, 2);
        assert_eq!(bottom_frame.inner_margin.bottom, 18);
    }
}
