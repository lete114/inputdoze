# InputDoze

**让你的输入休息一会儿。** 在设定时间内暂停键盘与鼠标输入——清洁键盘、离开座位、做演示，或者单纯想专注一会儿，都不会有误触落到其他应用里。

[English](README.md) | **简体中文**

![Dashboard](assets/screenshots/dashboard.png)

倒计时开始后，全屏遮罩接管屏幕，键盘和鼠标在计时结束前不会再传给任何应用：

![Locked](assets/screenshots/locked.png)

## 它能做什么

- **系统级暂停输入** —— 键盘与鼠标事件在到达任何应用之前就被拦截，不会有任何误输入或误点击。
- **倒计时结束自动释放** —— 可选 5、10、30 分钟，也可自定义秒／分钟／小时。归零时一定释放输入。
- **随时可以退出** —— 长按 **ESC 3 秒**解锁，提示下方的细进度条显示按住进度。轻点无效，不会误触解锁。
- **可选延迟启动** —— 设定 3、5、10 秒延迟。点击开始后遮罩立即出现并显示大号倒计时，你能看清还剩多久才真正锁定；延迟期间长按 **ESC 3 秒**可取消本次启动。
- **两种锁定界面** —— 全屏遮罩，或可移动的小窗口。
- **只显示真实结果** —— 已暂停的设备列表来自拦截的实际结果，而不是你拨动的开关。

## 安装

### macOS

从 [Releases 页面](https://github.com/lete114/inputdoze/releases) 下载最新的
`InputDoze-*.dmg`，打开后把 **InputDoze** 拖到「应用程序」快捷方式上。需要
macOS 11 或更新版本。

打开应用、授予它请求的权限（见下文），就可以开始打盹了。

更新会用新签名替换应用，因此 macOS 在升级后会再次要求辅助功能权限：到系统设置里把 InputDoze 关掉再打开一次即可。

### Windows

从 [Releases 页面](https://github.com/lete114/inputdoze/releases) 下载：

- `InputDoze-<version>-setup.exe` —— 安装给当前用户，创建开始菜单快捷方式和卸载项，不需要管理员权限。
- `InputDoze-<version>-portable.zip` —— 解压即用，不安装任何东西。

Windows 上无需任何系统授权。

### 从源码构建

需要 macOS 11 或更新版本、Xcode Command Line Tools，以及
[Rust](https://rustup.rs) 1.92 或更新版本。

```sh
git clone https://github.com/lete114/inputdoze
cd inputdoze
./release/macos/bundle.sh
open target/InputDoze.app
```

脚本会构建 release 二进制、封装成 `InputDoze.app`、签名，并把两者打包成
`target/InputDoze-<version>.dmg`。默认 ad-hoc 签名；如果登录钥匙串里有
`InputDoze Dev` 证书则用它签名，这样重建后系统授权不会失效。产物是对应当前
Mac 架构的单架构程序，不是通用包。

在 macOS 上请以 app 包形式运行：Dock／Finder 图标和系统权限记录都来自这个包。直接 `cargo run` 得到的是裸二进制——没有图标，且权限身份会绑定到你的终端。

## 权限

**macOS** —— 需要**辅助功能**权限（macOS 27 中显示为「设备控制和数据访问」），因为 InputDoze 创建的是既能监听、又能拦截的 active 事件 tap。首次运行时应用会显示权限卡片，点击它完成登记并打开设置面板，再打开开关即可。主窗口重新获得焦点时应用会自动重读授权状态，因此开始按钮会直接解锁，无需重启。

**Windows** —— 无需授权。输入钩子由普通权限进程安装。

## 隐私

InputDoze 完全在你的本机工作。

- 不记录、不保存、不外传你输入的内容。没有键值、没有字符、没有鼠标坐标——日志只记录事件类别和状态变化。
- 无遥测、无账号、无后台上报。唯一的外部动作是「关于」里的链接，会把网址交给你的默认浏览器打开。
- 偏好和日志都只存在于你自己的用户目录（见下表）。

## 文件位置

| 内容 | macOS | Windows |
|---|---|---|
| 偏好设置 | `~/.config/inputdoze/preferences.toml` | `%APPDATA%\inputdoze\preferences.toml` |
| 日志 | `~/Library/Logs/InputDoze/inputdoze.log` | `%LOCALAPPDATA%\InputDoze\logs\inputdoze.log` |

日志默认 `info` 级别。需要更多细节时用下面的方式启动：

```sh
open --env INPUTDOZE_LOG=debug target/InputDoze.app
```

出问题时先看日志——比如某次会话没有锁定，或者授权突然失效。

## 排查

**首次打开时 macOS 不允许运行。** 在访达里**右键 → 打开**一次，或到**系统设置 → 隐私与安全性**中放行。

**开始按钮不可用，并显示权限卡片。** macOS 尚未授予辅助功能权限。点击卡片；若列表中没有 InputDoze，可用卡片再触发一次，然后手动添加并开启。如果开关已经是开的、应用却仍提示需要权限，通常是重建后授权记录失效：把 InputDoze 从列表移除再重新添加。

**会话中键盘没有被拦截。** 在日志里找 `session: ... -> Locked`。如果会话确实进入了锁定、但输入仍然穿透，说明事件 tap 没有拿到授权，按上面的方式重新授权。

**卡在会话里。** 长按 **ESC 3 秒**就是解锁方式。如果应用完全没有响应，可从程序坞右键 → 退出，或用活动监视器结束它；进程退出时输入会立即释放，因为拦截随进程结束而终止。

## 配置

偏好以纯 TOML 保存，由应用写入：

```toml
duration_secs = 180
lock_view = "Fullscreen"      # 或 "Window"
auto_unlock = true            # 恒为 true：倒计时结束一定释放输入
theme = "System"              # "System" | "Light" | "Dark"
language = "FollowSystem"     # "FollowSystem" | "English" | "SimplifiedChinese"
start_delay_secs = 5
permission_onboarding_done = true
```

请尽量在应用内修改：应用每次保存都会重写整个文件，手写的注释和改动不会被保留。

## 开发

```sh
cargo build --workspace      # 构建全部 crate
cargo test --workspace       # 测试
cargo clippy --workspace --all-targets
cargo xtask icons            # 从 assets/icon.svg 重新生成图标
./release/macos/bundle.sh    # 生成 macOS .app 与 .dmg
```

工作区按层次划分：

| Crate | 职责 |
|---|---|
| `crates/app` | 生命周期、窗口、日志、打包入口 |
| `crates/ui` | Dashboard、设置、Doze View、主题、国际化（CPUI） |
| `crates/core` | 会话模型、状态机、命令 |
| `crates/input` | 基于 [`raw-input`](https://crates.io/crates/raw-input) 的输入适配器 |
| `crates/platform` | macOS／Windows 能力与权限检测 |
| `crates/storage` | 偏好持久化 |

## 许可

[MIT](LICENSE)

发现问题或有建议？[提交 issue](https://github.com/lete114/inputdoze/issues)。
