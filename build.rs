//! 构建脚本：Windows 上把应用图标作为资源（ID 1）嵌入 freemind-rs.exe。
//!
//! 资源管理器、桌面/开始菜单快捷方式与安装包卸载项都会读取 exe 内嵌图标；
//! 运行时窗口/任务栏图标由 `src/lib.rs` 的 `ViewportBuilder::with_icon` 另行设置。

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app-icon.rc");
        println!("cargo:rerun-if-changed=assets/app-icon.ico");
        embed_resource::compile("assets/app-icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("嵌入 Windows 应用图标资源失败");
    }
}
