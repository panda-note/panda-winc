# Panda Note 上游同步与 Windows 发版

## 分支约定

- `origin` 指向 `https://github.com/panda-note/panda-winc.git`。默认分支 `panda` 保存产品改动。
- `upstream` 指向 `https://github.com/DEEIX-AI/Winc.git`。组织仓库的 `dev` 只跟踪上游 `dev`。
- [Sync Winc dev](../../.github/workflows/panda-upstream.yml) 每周一 UTC 03:17 检查一次，也能手动触发。它只同步 `dev`，检测到分叉会停止。如果组织权限阻止工作流更新上游文件，维护者可以执行 `gh repo sync panda-note/panda-winc --branch dev` 再核对两端提交。
- [比较产品和上游](https://github.com/panda-note/panda-winc/compare/panda...dev)。上游的原始说明、发布工作流和模板存档于 [.github/upstream](../../.github/upstream)，不会在产品分支执行。

## 合入上游

首次克隆后添加一次上游。取回源码时跳过上游版本标签。

```console
git clone https://github.com/panda-note/panda-winc.git
cd panda-winc
git remote add upstream https://github.com/DEEIX-AI/Winc.git
git config remote.upstream.tagOpt --no-tags
git fetch upstream dev
git switch -c integrate-winc origin/panda
git merge --no-commit --no-ff upstream/dev
```

解决冲突时检查 `VERSION`、应用入口、更新链接和工作流。保留 Panda 的版本、应用标识、缓存路径及 `panda-note://capture` 注册。提交到集成分支，通过面向 `panda` 的 PR 测试和审查。

## 只打包

在 [Panda Note Windows](https://github.com/panda-note/panda-winc/actions/workflows/panda-release.yml) 选择 **Run workflow → panda**，留空 `retry_tag`。运行成功后下载 `panda-windows` 构建产物。默认手动运行和 PR 均不会发布。

本地使用 Windows x64、Rustup、Visual Studio C++ 构建工具和 Inno Setup 6。在仓库根目录编译后，用 `VERSION` 中的版本号替换下方的 `X.Y.Z`。

```console
cargo build --release --locked -p winc --bin panda
ISCC.exe /DReleaseVersion=X.Y.Z release/windows/panda.iss
```

安装包在 `release/out`。目前生成未签名的 Windows 安装包。安装前可用 `certutil -hashfile 安装包路径 SHA256` 和随附的校验文件核对。

## 发布正式版

1. 在 `panda` 上更新 [VERSION](../../VERSION)，在 [中文](notes-zh-cn.md) 和 [英文](notes-en.md) 的开头各增加一节，标题格式为 `## X.Y.Z · Windows x64`。
2. 合入产品分支，手动打包并验证旧版本升级、实例、笔记和 Raycast 速记。
3. 在已验证的提交上创建并单独推送 `panda-vX.Y.Z` 标签。此操作将公开发布。
4. 若标签已推送且发布失败，在 `panda` 分支手动运行工作流并填写原标签 `retry_tag`。工作流使用标签对应的源码重新验证、打包和公开发布，无需移动标签。

```console
git tag -a panda-vX.Y.Z -m "Panda Note X.Y.Z" <已验证的提交>
git push origin refs/tags/panda-vX.Y.Z
```

[发布工作流](../../.github/workflows/panda-release.yml) 会核对标签、分支归属、更新说明和 Windows 版本资源。测试与校验通过后，安装包、SHA-256 和中英文说明上传到 [GitHub Releases](https://github.com/panda-note/panda-winc/releases)。客户端从 File 菜单和升级提示打开此页面，由用户下载并运行安装包。
