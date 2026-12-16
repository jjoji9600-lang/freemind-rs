//! freemind-rs 的 Android 动态库（cdylib）包装入口。
//!
//! 本 crate 是独立 Cargo workspace，只在 Android 构建中把 winit 固定到
//! PR #4451 的提交，从而获得基础 Android IME 事件支持；桌面构建仍使用
//! crates.io 上的 winit 0.30.13。
//!
//! `android_main` 与 JNI 函数必须由最终 cdylib 直接导出，所以放在这个包装层；
//! 具体 GUI 启动与安全区状态由核心库 `freemind_rs` 提供。

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    freemind_rs::run_android_ui(app);
}

/// Java `MainActivity.onApplyWindowInsets` 的 JNI 回调：把系统栏/挖孔留白传给 UI。
///
/// JNI 符号名由 Java 包名、类名和方法名决定；修改 `namespace`、应用 ID 或
/// `MainActivity` 包路径时，需要同步更新此函数名与 Java 侧的 native 声明。
#[cfg(target_os = "android")]
#[allow(non_snake_case)]
#[no_mangle]
pub extern "C" fn Java_io_github_jjoji9600_freemindrs_MainActivity_nativeSetSafeArea(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    freemind_rs::set_android_safe_area(left, top, right, bottom);
}
