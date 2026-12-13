//! Localization (spec §18): English + Simplified Chinese.
//!
//! Uses CPUI's Fluent-based i18n (verified in the Spike):
//! `Translations::new().add("en-US", ...).add("zh-CN", ...).install()`,
//! then lookups via the `t!` macro. `set_language` switches at runtime.
//!
//! # Fluent shape
//!
//! CPUI 0.1.4 hands the Fluent source to `fluent-bundle 0.16`, whose parser
//! only accepts ASCII-alphabetic message ids and attributes; a message id
//! cannot contain a leading digit or a dot. `t!("status.ready")` is therefore
//! resolved as *attribute* `ready` of message `status`, not as a message id
//! `status.ready`. Every Dashboard string is declared with that shape — a
//! parent message value plus attribute lines — verified with the actual
//! parser (the earlier flat `status.ready = Ready` form, which resembles
//! prefixed message ids, does not parse and would print the raw id).

use cpui::i18n::Translations;

/// Installs both bundled languages. Called once at startup, before the first
/// frame so `t!` lookups resolve.
pub fn install() {
    Translations::new()
        .add("en-US", en_fluent())
        .add("zh-CN", zh_fluent())
        .install();
    // Do not force a language here: `install()` already chose the best of the
    // installed languages against the system preferences, with the source
    // language (en-US) as the fallback. The stored preference is applied on
    // top of that by the app layer (`apply_language`), including resolving
    // `FollowSystem` at runtime.
}

/// Returns problems in the bundled translations, if any (parity between the
/// bundles, unknown keys, mismatched variables). Used by tests so a new string
/// can never silently resolve to its raw id.
pub fn validation_errors() -> Vec<String> {
    Translations::new()
        .add("en-US", en_fluent())
        .add("zh-CN", zh_fluent())
        .check()
}

fn en_fluent() -> &'static str {
    r#"
app = App
    .title = InputDoze
    .tagline = Let Your Inputs Take a Rest
status = Status
    .ready = Ready
    .readyHint = Ready to Doze
    .readyDesc = Choose a duration and pause your inputs
    .preparing = Preparing
    .preparingDesc = Initializing the system input hook…
    .lockedTitle = Inputs Paused
    .lockedDesc = Remaining { $time } · Hold Esc for 3s to unlock.
    .unlocking = Unlocking
    .restoredTitle = Inputs Restored
    .restoredDesc = All paused input devices have been cleanly released.
    .dismiss = Got it
    .errorTitle = Could Not Start Doze
    .errorDesc = Failed to register the system input hook. Check permissions or retry.
    .recoveryTitle = Recovery Failed
    .recoveryDesc = Inputs could not be released. Dismiss this and try again.
    .remaining = { $seconds }s remaining
start = Start Doze
device = Device
    .keyboard = Keyboard
    .mouse = Mouse
    .touchpad = Touchpad
    .touchscreen = Touchscreen
deviceStatus = Device status
    .active = Active
    .available = Available
    .permissionRequired = Permission required
    .unsupported = Unsupported
duration = Duration
    .fiveMinutes = 5 minutes
    .fiveMinutesShort = 5m
    .tenMinutesShort = 10m
    .thirtyMinutesShort = 30m
    .valueSeconds = { $value }s
lockView = Lock view
    .fullscreen = Fullscreen
    .window = Window
dashboard = Dashboard
    .devices = Devices
    .duration = Duration
    .lockView = Lock view
    .custom = Custom
    .start = Start Doze
    .cancel = Cancel Doze
    .cancelStart = Cancel
    .delaying = Locking in { $value }s
    .emergency = Emergency unlock:
    .holdEsc = Hold ESC for 3s
    .unitSeconds = seconds
    .unitMinutes = minutes
    .unitHours = hours
doze = Doze view
    .inputsPaused = Inputs paused
    .restoring = Restoring inputs…
    .unableRestore = Unable to restore inputs
    .timeLeft = Time left
    .noPausedDevices = No devices paused
    .holdEscHint = Hold ESC for 3s to unlock
settings = Settings
    .title = Settings
    .general = General
    .appearance = Appearance
    .about = About
    .permissions = Permissions
    .theme = Theme
    .language = Language
    .version = Version
    .startDelay = Start delay
    .startDelayDesc = Wait this long after clicking Start before locking input
    .delayImmediate = Immediate
    .aboutDesc = A lightweight, cross-platform desktop tool built with Rust and CPUI that pauses keyboard and mouse input while you clean them, present, or step away.
    .repository = GitHub Repository
    .feedback = Send Feedback
    .permTitle = Input interception
    .permDesc = Requires the Accessibility permission to work
    .permNoGate = This platform intercepts input through low-level system hooks; no permission is needed
    .granted = Granted
    .notGranted = Not granted
    .permissionsHelp = About input permissions
    .macNote = macOS gates the input hook behind the Accessibility permission (System Settings → Privacy & Security → Accessibility, shown as Device Control and Data Access on macOS 27). If InputDoze is not listed yet, click this card to trigger the system prompt, then follow it to add and enable InputDoze.
    .windowsNote = This platform installs low-level input hooks from the application itself; there is no system permission to grant and no settings page to visit.
theme = Theme
    .system = Follow system
    .light = Light
    .dark = Dark
language = Language
    .system = Follow system
    .english = English
    .chinese = 简体中文
onboarding = First-run permission setup
    .title = Grant accessibility access
    .desc = InputDoze needs the Accessibility permission to pause keyboard and mouse input system-wide. You can grant it now or later; Start stays disabled until it is granted.
    .grant = Grant permissions
    .skip = Skip for now
guide = Permission guide
    .title = Accessibility required
    .desc = Grant Accessibility to start.
    .grant = Open permissions
"#
}

fn zh_fluent() -> &'static str {
    r#"
app = 应用
    .title = InputDoze
    .tagline = 让你的输入休息一会儿
status = 状态
    .ready = 就绪
    .readyHint = 可以开始打盹
    .readyDesc = 选择时长让输入暂停休息
    .preparing = 准备中
    .preparingDesc = 正在初始化系统输入钩子…
    .lockedTitle = 输入已暂停
    .lockedDesc = 剩余 { $time } · 长按 ESC 3 秒解锁。
    .unlocking = 正在解锁
    .restoredTitle = 输入已恢复
    .restoredDesc = 所有暂停的输入设备均已安全释放。
    .dismiss = 知道了
    .errorTitle = 无法开始打盹
    .errorDesc = 系统输入钩子注册失败，请检查权限或重试。
    .recoveryTitle = 恢复失败
    .recoveryDesc = 输入未能释放，请关闭提示后重试。
    .remaining = 剩余 { $seconds } 秒
start = 开始打盹
device = 设备
    .keyboard = 键盘
    .mouse = 鼠标
    .touchpad = 触控板
    .touchscreen = 触摸屏
deviceStatus = 设备状态
    .active = 已启用
    .available = 可用
    .permissionRequired = 需要权限
    .unsupported = 不受支持
duration = 时长
    .fiveMinutes = 5 分钟
    .fiveMinutesShort = 5 分
    .tenMinutesShort = 10 分
    .thirtyMinutesShort = 30 分
    .valueSeconds = { $value } 秒
lockView = 锁定界面
    .fullscreen = 全屏
    .window = 窗口
dashboard = 仪表盘
    .devices = 设备
    .duration = 时长
    .lockView = 锁定界面
    .custom = 自定义
    .start = 开始打盹
    .cancel = 取消打盹
    .cancelStart = 取消
    .delaying = { $value } 秒后锁定
    .emergency = 紧急解锁：
    .holdEsc = 长按 ESC 3 秒
    .unitSeconds = 秒
    .unitMinutes = 分钟
    .unitHours = 小时
doze = Doze
    .inputsPaused = 输入已暂停
    .restoring = 正在恢复输入…
    .unableRestore = 无法恢复输入
    .timeLeft = 剩余时间
    .noPausedDevices = 暂无已暂停设备
    .holdEscHint = 长按 ESC 3 秒解锁
settings = 设置
    .title = 设置
    .general = 常规
    .appearance = 外观
    .about = 关于
    .permissions = 权限
    .theme = 主题
    .language = 语言
    .version = 版本
    .startDelay = 启动延迟
    .startDelayDesc = 点击开始后等待此时长再锁定输入
    .delayImmediate = 立即
    .aboutDesc = 一款基于 Rust 与 CPUI 构建的轻量级跨平台桌面工具，用于在清洁键盘或鼠标时安全暂停输入，避免误触操作。
    .repository = GitHub 仓库
    .feedback = 发送反馈
    .permTitle = 输入拦截权限
    .permDesc = 需要「辅助功能」权限才能正常工作
    .permNoGate = 本系统通过底层输入钩子拦截输入，无需额外授权
    .granted = 已授权
    .notGranted = 未授权
    .permissionsHelp = 关于输入权限
    .macNote = macOS 将输入钩子交给「辅助功能」权限管理（系统设置 → 隐私与安全性 → 辅助功能，macOS 27 中显示为「设备控制和数据访问」）。若列表里还没有 InputDoze，点击本卡片触发系统弹窗，按提示添加并开启即可。
    .windowsNote = 本系统的应用程序直接安装底层输入钩子来拦截输入，没有需要授予的系统权限，也没有对应的设置页面。
theme = 主题
    .system = 跟随系统
    .light = 浅色
    .dark = 深色
language = 语言
    .system = 跟随系统
    .english = English
    .chinese = 简体中文
onboarding = 首次启动权限设置
    .title = 授予辅助功能权限
    .desc = InputDoze 需要「辅助功能」权限才能在系统范围内暂停键盘与鼠标输入。你可以现在授权或稍后再说；授权前「开始打盹」保持禁用。
    .grant = 前往授权
    .skip = 暂时跳过
guide = 权限引导
    .title = 需要辅助功能权限
    .desc = 授予「辅助功能」权限后才能开始。
    .grant = 打开权限设置
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bundled translations must be mutually consistent (same ids and
    /// variables per (message, attribute), none missing). Without this, a
    /// `t!` lookup silently falls back to printing the raw key.
    #[test]
    fn bundles_are_consistent_and_complete() {
        let problems = validation_errors();
        assert!(
            problems.is_empty(),
            "translation validation problems:\n{}",
            problems.join("\n")
        );
    }

    /// Spot-check the attribute lookups that the dashboard relies on resolve
    /// through the real catalog, not the raw-id fallback.
    #[test]
    fn dashboard_keys_resolve() {
        install();
        // install() picks the system language; switch explicitly so
        // the zh-CN bundle is the one under test.
        assert!(cpui::i18n::set_language("zh-CN"));
        assert_eq!(cpui::t!("dashboard.start").to_string(), "开始打盹");
        assert_eq!(cpui::t!("status.ready").to_string(), "就绪");
        assert_eq!(cpui::t!("duration.fiveMinutes").to_string(), "5 分钟");
        assert_eq!(
            cpui::t!("status.remaining", seconds = 42).to_string(),
            "剩余 42 秒"
        );
    }
}
