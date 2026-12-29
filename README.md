# PopDock

**选中文字，即刻唤出动作栏。** —— Windows 上的 PopClip 替代品，更快、更好看、更能扩展。

PopDock 常驻系统托盘。在任意应用里划选或双击选中一段文字，鼠标旁立刻弹出一条毛玻璃质感的悬浮动作栏：复制、剪切、粘贴、**贴到屏幕**、搜索、翻译、朗读、大小写转换、整理文本、字数统计……全部一步完成，且**不抢焦点**。

> 官网与下载：[zyhcs.github.io/popdock](https://zyhcs.github.io/popdock/) · [GitHub Releases](https://github.com/zyhcs/popdock/releases)

## 为什么是 PopDock

| | PopClip (macOS) | 常见 Windows 工具 | PopDock |
|---|---|---|---|
| 性能 | 原生 | 多为 Electron，常驻内存 150MB+ | **Rust 内核 + 系统 WebView2**，常驻内存仅十几 MB |
| 界面 | 精致 | 大多朴素 | 毛玻璃胶囊条 + 弹性动效 + 深浅色主题 |
| 选区捕获 | 辅助功能 API | 多数只能复制 | 全局低级鼠标钩子 + 剪贴板序列号检测，自动恢复原剪贴板 |
| 扩展 | 插件商店 | 固定功能 | 动作注册表 + 按内容显示规则，易于扩展 |

## 功能

- **划选 / 双击选词触发**：拖选文字松开，或双击选中一个词，动作栏出现在光标附近（空间不足时自动翻到上方，并贴合显示器工作区）。
- **不抢焦点**：悬浮窗使用 `WS_EX_NOACTIVATE` + `SWP_NOACTIVATE`，弹出和点击都不会夺走当前应用的焦点，选区保持高亮，剪切/粘贴/替换动作可直接作用于原应用。
- **内置 13 个动作**：
  - 剪贴板组：`复制` `剪切` `粘贴` `贴到屏幕`（把选中的文字钉成一张置顶小贴纸，可拖动、复制、一键关闭，跨窗口随时查看）
  - 网页组：`搜索`（Bing / Google / 百度 / DuckDuckGo）`翻译`（Google 翻译 / Bing 翻译）`打开链接`（仅当选区是网址时出现）
  - 工具组：`朗读`（Windows 系统语音）`全部大写` `全部小写` `首字母大写` `整理文本` `字数统计`
- **可配置**：托盘右键「设置…」可调整主题、**动作栏位置（自动 / 光标下方 / 光标上方）**、**悬停提示气泡位置（动作栏上方 / 下方）**、触发方式、触发延迟、文本上限、搜索引擎、翻译服务，以及动作的启用与**拖拽排序**（按住行首手柄上下拖动，也可用 ↑ ↓ 微调）。配置保存在 `%APPDATA%\com.zyhcs.popdock\config.json`。
- **应用内更新**：设置页「更新」可手动检查或自动检查 GitHub 上的新版本；支持应用内下载安装包（实时进度、可取消），下载完成后一键静默安装到当前安装目录并自动重启；网络超时或下载失败时提供「前往官网下载」入口。
- **托盘常驻**：关闭设置窗口不退出；托盘菜单可退出。

## 技术方案

**Rust + Tauri v2 + 原生 TypeScript/CSS（无前端框架）**，Windows 优先。

- 后端（`src-tauri/`）：纯 Rust。
  - `win.rs`：手写极简 Win32 FFI（`user32` / `kernel32`，不依赖完整的 `windows` crate，编译快、体积小）——低级鼠标钩子、无焦点窗口、显示器工作区、`keybd_event` 组合键模拟。
  - `hook.rs`：`WH_MOUSE_LL` 全局鼠标钩子线程 + 选区判定工作线程（拖选位移阈值、双击时间窗、点击栏外自动收起）。
  - `lib.rs`：Tauri 命令、贴纸窗口与托盘。
  - `update.rs`：检查更新（GitHub Releases API）、带进度与超时的安装包下载、调用 NSIS 安装器静默覆盖安装并重启。
- 前端（`src/`）：三个页面——动作栏 `index.html`、设置页 `settings.html` 与屏幕贴纸 `pin.html`，Vite 打包。
- 为什么不是 Electron：Electron 单进程常驻内存通常在 150MB 以上，启动与交互延迟明显；Tauri 使用系统自带的 WebView2，Rust 侧几乎零开销，同时保留 CSS 能做出的最好看的 UI。

### 选区文本是怎么拿到的

1. 钩子检测到「拖选后松开」或「双击选词」；
2. 记录当前剪贴板文本与序列号（`GetClipboardSequenceNumber`）；
3. 向当前前台窗口发送 `Ctrl+C`，轮询序列号变化（上限 220ms，实际通常 < 30ms）；
4. 读取剪贴板文本后**立即恢复**用户原来的剪贴板文本；
5. 把文本与光标坐标发给动作栏窗口，前端渲染后回报尺寸，Rust 用 `SetWindowPos` 把窗口放到光标旁并显示。

### 目录结构

```
popdock/
├─ index.html            # 悬浮动作栏页面
├─ settings.html         # 设置页面
├─ pin.html              # 屏幕贴纸（便签）页面
├─ src/
│  ├─ main.ts            # 动作栏逻辑：渲染动作、执行、定位、显示信息
│  ├─ actions.ts         # 内置动作定义（图标、可见条件、执行逻辑）
│  ├─ settings.ts        # 设置页逻辑（含检查更新 UI）
│  ├─ pin.ts             # 贴纸逻辑：拖动、复制、关闭、自适应高度
│  ├─ styles.css         # 动作栏样式（毛玻璃、动效、主题变量）
│  ├─ settings.css       # 设置页样式
│  ├─ pin.css            # 贴纸样式
│  └─ types.ts           # 配置类型与默认值
├─ src-tauri/
│  ├─ src/lib.rs         # Tauri 命令、托盘、应用入口
│  ├─ src/hook.rs        # 鼠标钩子与选区判定
│  ├─ src/win.rs         # Win32 FFI 与选区捕获
│  ├─ src/config.rs      # 配置读写与版本迁移
│  ├─ src/update.rs      # 检查更新、下载安装包、静默安装
│  ├─ tauri.conf.json    # 窗口与打包配置
│  └─ capabilities/      # Tauri 权限
└─ scripts/gen_icons.py  # 图标生成脚本
```

## 开发

环境要求：Windows 10/11（x64）、[Rust](https://rustup.rs)、Node.js 20+、Visual Studio C++ Build Tools、WebView2 Runtime（Win11 自带）。

```bash
npm install
npm run tauri dev      # 开发运行（托盘出现图标即可使用）
npm run tauri build    # 打包 NSIS 安装包（bundle/nsis/PopDock_<版本>_x64-setup.exe）与便携 exe
```

产物位于 `src-tauri/target/release/`：`popdock.exe` 及 `bundle/` 下的安装包。

## 故障排查

- **日志**：`%TEMP%\popdock.log`（每次启动重写），记录托盘/钩子/选区捕获/窗口定位全过程；前端错误也会通过 `debug_log` 命令写入。反馈问题时附上该文件即可。
- **托盘图标不见了**：Windows 11 默认把新应用的托盘图标收进右下角 `^` 溢出面板，点开即可看到；想常驻显示可在「设置 → 个性化 → 任务栏 → 其他系统托盘图标」里打开 PopDock。
- **启动后既没有托盘图标也没有动作栏**：确认是从资源管理器 / 开始菜单正常启动的，而不是被某些沙箱化终端、CI 或自动化工具拉起的——在受限作业对象里 WebView2 渲染进程无法创建，程序会卡在窗口初始化之前。日志里出现 `WARNING: startup still blocked after 8s` 即为此情况。

## 已知限制

- 仅支持 Windows（x64）。架构上为跨平台留了余地，后续可移植 macOS / Linux。
- 选区捕获基于模拟 `Ctrl+C`：对管理员权限运行的窗口（UIPI 限制）或禁用复制的应用无效。
- 仅备份/恢复剪贴板中的**文本**；若原剪贴板是图片或文件，捕获选区后剪贴板会变为选中的文字。
- 「朗读」依赖 Windows 自带的 `System.Speech`（SAPI）与已安装的语音包。
- 暂无开机自启开关（可手动把 `popdock.exe` 快捷方式放进「启动」文件夹）。
- 自动更新从 GitHub Releases 下载安装包，需要能访问 GitHub；下载超时（连接 15 秒 / 读取 20 秒）或失败时，界面会给出「前往官网下载」按钮。

## 路线图

- [ ] 插件系统：JSON 清单 + JS 脚本定义自定义动作，支持脚本商店
- [ ] 更多内置动作：AI 润色 / 摘要、OCR、打开为二维码、日期解析、单位换算
- [ ] 划词即译（悬浮翻译气泡，不跳网页）
- [ ] 开机自启、快捷键触发
- [x] 动作栏位置 / 提示气泡位置偏好、动作拖拽排序
- [x] 贴到屏幕（置顶便签）
- [x] 应用内检查更新、下载并覆盖安装
- [ ] 富剪贴板完整备份（图片 / HTML / 文件）
- [ ] macOS 版本（辅助功能 API + 原生悬浮面板）

## License

[MIT](./LICENSE)
