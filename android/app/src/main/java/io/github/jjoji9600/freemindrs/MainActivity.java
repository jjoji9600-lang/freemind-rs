package io.github.jjoji9600.freemindrs;

import android.os.Bundle;
import android.view.View;

import androidx.core.graphics.Insets;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;

import com.google.androidgamesdk.GameActivity;

/**
 * 最小 GameActivity 壳：加载 Rust 动态库，界面由 eframe/winit 的 android_main 启动。
 *
 * 选择 GameActivity 而不是 NativeActivity，是为了后续具备输入法（IME）、
 * Storage Access Framework 与剪贴板等 Android 集成能力。
 */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("freemind_rs_android");
    }

    /** Java 侧（UI 线程）-> Rust：系统栏与挖孔留白，单位为物理像素。 */
    private static native void nativeSetSafeArea(int left, int top, int right, int bottom);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // 统一在旧/新 Android 上都按 edge-to-edge 布局；系统栏留白由 Rust UI 处理。
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        super.onCreate(savedInstanceState);
    }

    @Override
    public WindowInsetsCompat onApplyWindowInsets(View view, WindowInsetsCompat insets) {
        WindowInsetsCompat result = super.onApplyWindowInsets(view, insets);
        Insets safe = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
        nativeSetSafeArea(safe.left, safe.top, safe.right, safe.bottom);
        return result;
    }
}
