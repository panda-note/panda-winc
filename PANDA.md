# Panda Note · Windows 开发指南

本地编译后从 [Panda.cmd](Panda.cmd) 启动。默认连接 Panda Server，复用旧版配置与当前 Windows 登录用户的凭据。也可以直接运行 panda.exe，启动器和同步均由同一个 Rust 可执行文件提供。构建和上游同步见[发布说明](release/panda/README.md)。

## 当前工作流

- 首次启动读取旧版实例地址，用 HTTPS 获取笔记本、任务和全文。后续先打开本地副本，再刷新服务端。凭据不会写入仓库、工作区或命令行。
- 实例分别缓存。服务器副本保存在 %LOCALAPPDATA%\PandaWinc\<实例标识>\Connected。此目录含明文笔记和待办，请按私人文件保管。
- 正文和任务编辑先在本地保存，然后同步。任务第一行是标题，空一行后是正文。任务勾选独立保存。新笔记写入正文或提交自定义标题后才创建远端记录。普通新笔记和速记默认标题为 Untitled。未同步笔记直接显示在目标笔记本里，未选择笔记本时归入 Inbox。日志新建到 Journal/年/月。
- 服务端变化约每 45 秒拉取一次。底栏 Saved 表示本地已保存，Synced 表示上次同步成功。若状态提示冲突，保留当前本地内容和服务器版本，停止对冲突项自动提交。当前还没有图形化合并器。创建请求超时留下 .sending 标记，核对远端后再处理，不会盲目重复创建。
- 已接入同实例的私有图片缓存，兼容旧版 /api/v1/resources 链接。仅请求配置实例的资源路径，禁用自动重定向。文件保存在可执行文件旁的 data/cache/markdown-images。
- 早期离线草稿仍在实例目录的 Notes 和 Tasks。离线原型内容不自动上传。

## 设置和实例

从 File → Settings、Ctrl+, 或 SPC , 直接打开设置。Appearance → Show split view button 默认关闭，勾选后当前实例显示分栏按钮，SPC s 始终可用。浮窗可按住标题右侧空白处拖动，不提供侧栏。

通过 File → Instances 或 SPC i 添加实例。填写完整的 HTTPS API 地址（例如 https://example.com/panda/api/v1），选择用户名密码或 API Token，点击 Connect。登录会向服务端申请一个桌面令牌，仅令牌存入 Windows 凭据管理器。首次启动没有实例时自动打开此面板，也可以运行 Panda.cmd --settings。
切换到其他实例会另开窗口并记为下次启动的默认实例，原窗口继续使用原实例。不同实例间不搬移笔记。多个窗口同时打开时，全局速记热键由先注册成功的实例占用。

## Panda Bamboo 主题

默认使用 Panda Note 0.3.1 的 Panda Bamboo 和 Panda Bamboo Dark，首次启动跟随 Windows。Settings → Appearance 可选择 System、Light 或 Dark，并为当前明暗模式选择独立主题。色卡展示实际背景色、强调色和语法色。SPC u 在浅色和深色间切换，View → Follow system theme 恢复跟随系统。选择保存在当前构建目录的 data/config.json。

## 笔记浮窗

在笔记里按 SPC o 或 Ctrl+Shift+O 弹出当前编辑器。主窗可用同一快捷键或 Back to floating window 聚焦已有浮窗。浮窗默认不置顶，使用 Always on top、SPC k 或 Ctrl+Shift+T 切换。单击标题可改名，SPC v 切换预览。关闭浮窗或在浮窗按 SPC o / Ctrl+Shift+O 将编辑器移回主窗。切到另一篇笔记时原浮窗保存后关闭。普通浮窗首次默认 600 × 480，再次弹出时在屏幕可用范围内恢复位置和大小。

## 速记和回收站

- 主窗口按 SPC c，或在连接版运行期间按 Ctrl+Shift+Space。如果其他程序已注册该全局热键，可用 File → Quick Capture。速记复用未提交的本地草稿。Capture、Ctrl+Enter、SPC w 或 :wq 提交为 Untitled。关闭后再次打开可继续未提交的草稿。Ctrl+Shift+T 切换浮窗置顶。
- 在列表右键、笔记更多菜单或命令面板选 Move to Trash。左栏 Trash 打开可搜索的回收站，选中后 Enter 或单击恢复。只有软删除，不提供永久删除。联网操作经同步队列处理，离线时需等待重新连接。
- 主窗口一次显示一篇笔记，默认使用可编辑预览。标题暂不可用时显示 Untitled，不展示文件标签。手动选择源码或分栏只影响当前文档。
- 正文停输约 250 毫秒后自动保存到本地，切换笔记、关闭窗口或退出时会等待写入完成。保存失败或冲突时请先检查当前笔记。服务器同步独立进行。
- 私有附件缓存晚于正文加载时，预览会在缓存写入后重试。

## 快捷键

正文中按 i 进入插入，Esc 回到 Normal。Normal 模式按空格查看按键表，输入法组词期间保留空格。

| 按键 | 操作 |
| --- | --- |
| SPC p 或 Ctrl+Shift+P | 命令面板，支持按命令名称、分组和快捷键筛选 |
| SPC l | Markdown lint 问题列表，Enter 跳转 |
| SPC d | 将当前笔记移入回收站 |
| SPC n 或 Ctrl+N | 新建笔记，直接进入正文的 Insert 模式 |
| SPC j | 打开或创建今日日志 |
| SPC / | 同时搜索本地笔记和待办的标题、正文。上下键或 Tab、Shift+Tab 切换结果，Enter 打开，Esc 关闭 |
| SPC c / o | 速记浮窗 / 弹出或移回笔记 |
| SPC k | 切换窗口置顶 |
| SPC v / s | 可编辑预览 / 分栏预览 |
| SPC t / a | 切换待办 / 打开 New Todo 弹窗 |
| SPC u | 切换浅色与深色 |
| SPC , / SPC i | 设置 / 实例管理 |
| w / b / e | 中文按结巴分词移动，W 保留按空白跳转 |
| SPC m | 打开当前笔记或待办的更多操作 |
| SPC w / r | 本地保存 / 立即刷新 |

## 主窗口

顶栏左侧仅保留主菜单和应用名称。可通过 View → Toggle sidebar 切换侧栏。菜单内按 File、Edit、View 和当前笔记或待办分组。中间搜索笔记，空白处可拖动窗口。命令面板和笔记搜索共用键盘操作，作用范围独立。

第二行依次显示 Notes / Todos、当前笔记本或筛选名称及数量、标题和编辑工具。浮窗保留单行标题栏。

## 常用操作

- 顶栏搜索框与 SPC / 默认同时匹配 Notes 和 Todos，标题命中排在正文命中前。未保存的当前内容也参与搜索。
- 在 Notes 列表点击 New Note（窄栏显示 +）。新笔记默认标题为 Untitled，放入当前笔记本，未选择时放入 Inbox。可直接输入正文，点击标题后按 Enter 或 Tab 提交。未输入正文且未改名的空笔记只留在本地，主动改名后即使没有正文也可以同步。
- 在 Todos 列表点击 New Todo，或按 SPC a、Ctrl+Shift+N。标题默认聚焦，Tab 与 Shift+Tab 在标题和详情间切换。标题栏按 Enter 创建，详情中 Enter 换行。Ctrl+Enter 提交，Esc 取消。
- Settings → Editor → Markdown lint 默认开启，输入停止约 350 毫秒后在本地检查笔记，不更改内容。底栏点击 Lint 或按 SPC l 打开问题列表，可按编号或内容筛选。当前支持标题层级、多个一级标题、标题空格与缩进、空标题、行尾空格、制表符缩进、连续空行、代码块语言、链接文字空格、空链接和图片替代文字。单次最多显示 200 条。
- 单击正文上方的标题可直接改名，Enter 或单击其他区域提交，Esc 放弃。待办标题修改对应正文第一行。
- 左栏笔记本旁的加号新建根目录。右键笔记本可在该目录新建笔记、创建子目录或改名。
- 中栏右键操作点中的笔记或待办。标题栏的省略号和 SPC m 操作当前编辑项。笔记菜单支持改名、置顶、按层级移动和弹出。
- 待办菜单可切换完成状态、设置或清除截止日期、修改优先级、关联和打开笔记。日期按 YYYY-MM-DD 输入。
- 移动和关联菜单打开后可输入文字筛选，方向键或 Tab、Shift+Tab 选择，Enter 确认，Esc 清除筛选或关闭。
- 连接工作区的操作先写入 Actions 目录。空白草稿需要先输入正文，才能提交这些操作。网络故障会保留待提交项。服务端拒绝的操作保留为 .rejected，创建目录后无法确定结果的操作保留为 .sending，需要核对后手动处理。

## 开发与验证

使用 Windows Rust MSVC 工具链。启动器和界面均由 panda.exe 提供，运行时无需脚本环境。

```text
cargo test --locked -p panda-core
cargo test --locked -p winc-app --features panda --lib panda_
cargo build --locked -p winc --bin panda
target\debug\panda.exe
```

设置 WINC_SNAPSHOT_DIR 后运行界面测试，可输出离屏截图。只读服务器检查使用 cargo test --locked -p panda-core --test account -- --ignored，需要当前账户已有 Windows 凭据。该检查拉取到临时目录，不提交本地修改。

发布构建用 cargo build --release --locked -p winc --bin panda，直接运行 target/release/panda.exe。设置在主窗内打开。启动、实例和同步逻辑在 crates/panda-core/src，设置状态和绘制分别在 crates/winc-app/src/app/panda/settings.rs 和 crates/winc-app/src/view/panda/settings.rs。

## Windows 正式安装包

从仓库根目录使用 MSVC Rust 和 Inno Setup 6 构建，ISCC 需在 PATH 中。在 cmd 中运行以下命令。

```cmd
cargo build --release --locked -p winc --bin panda
set /p PANDA_VERSION=<VERSION
ISCC /DReleaseVersion=%PANDA_VERSION% release\windows\panda.iss
```

安装包输出到 `release/out`，沿用 0.3.1 的 AppId 和当前用户安装目录。只打包程序与许可文件，实例和缓存留在用户目录。
Raycast 的 Open URL 或 Quicklink 填 `panda-note://capture`。安装程序为当前用户注册该协议。已有实例时，重复调用应聚焦已有速记浮窗。
