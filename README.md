# Panda Note

Windows 原生笔记客户端，连接 [Panda Server](https://github.com/panda-note/panda-server)。正文默认以可编辑的 Markdown 预览打开，支持 Vim、中文分词、全文搜索、任务管理和独立置顶小窗。编辑先保存到本机，再同步到实例。

[Windows 正式版](https://github.com/panda-note/panda-winc/releases) · [开发指南](PANDA.md) · [同步和发版](release/panda/README.md)

## 开始使用

安装 Windows x64 版后，打开 **File → Instances**，填入服务器的 HTTPS API 地址并登录。在 **File → Settings** 可以调整主题、界面字号、编辑器字号、预览字号及 Markdown 高亮。

按 Esc 进入 Normal 模式，再按 Space 查看命令。Raycast 可通过 `panda-note://capture` 打开速记。

| 快捷键 | 操作 |
| --- | --- |
| `SPC n` | 新建笔记并开始写正文 |
| `SPC j` | 打开今天的日志 |
| `SPC /` | 搜索笔记和待办 |
| `SPC c` | 打开速记 |
| `SPC o` | 弹出或收回笔记 |
| `SPC ,` | 打开设置 |

## 本地构建

在 Windows 上安装 Rustup 和 Visual Studio C++ 构建工具，使用仓库指定的 Rust 工具链。

```console
cargo build --locked -p winc --bin panda
target\debug\panda.exe
```

## 项目来源

Panda Note 基于 [DEEIX-AI/Winc](https://github.com/DEEIX-AI/Winc) 开发。产品分支为 `panda`，`dev` 跟踪上游。安装包、发布标签和更新日志由 Panda Note 独立维护。改动包括笔记工作区、实例和同步、编辑与搜索、主题及 Windows 发布。上游版权和许可信息见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。
