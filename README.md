# Zed Codex Markdown

基于 [Zed 0.227.1](https://github.com/zed-industries/zed/tree/v0.227.1) 的社区分支，在原生 Markdown 预览中采用接近 Codex 会话的排版，提供简体中文和英文界面。当前发布平台为 Windows x64。

[下载最新版](https://github.com/runrunrain/zed/releases/latest) · [版本记录](CHANGELOG.md) · [排版示例](examples/markdown/reading.md) · [上游说明](README.upstream.md)

## 开始使用

1. 下载发布页中的 Windows x64 ZIP，完整解压，在根目录启动 `Zed.exe`。当前版本未经代码签名。
2. 打开 `examples/markdown/reading.md`，在编辑区按 **Ctrl+Shift+V** 打开预览。
3. 选择浅色主题（例如 One Light）可获得白底深色正文。深色主题沿用编辑器配色。界面字号控制预览字号，建议从 16 开始。

预览在宽窗口内居中，窄窗口内自动换行。标题、段间距、橙色链接和圆角行内代码均由原生渲染器绘制。段首文件链接带图标，文件链接中的片段暂不支持精确定位。

## 表格预览

Markdown 表格跟随主题，采用加粗表头、横向细分隔线和宽松行距，保留文档指定的列对齐方式。

直接打开本地 [Excel 示例](examples/xlsx/schedule.xlsx) 查看原生只读网格。支持工作簿内嵌的 PNG、JPEG 等常见图片。按住鼠标左键可在图片或表格上拖动画布。底部切换工作表，Shift + 滚轮横向滚动，单击单元格后可按 Ctrl+C 复制。预览保留常用单元格样式，不重新计算公式，不显示图表或复杂条件格式。文件大小上限为 64 MiB，解压后为 192 MiB。解析使用 [umya-spreadsheet](legal/umya-spreadsheet.txt)。

## 设置与更新

默认使用简体中文。在常规设置中切换界面语言，也可以把 `settings.json` 中的 `ui_language` 设为 `"en"` 或 `"zh-CN"`。部分动态消息、扩展和外部工具输出可能保留英文。

Windows 版使用独立的 `ZedCodexMarkdown` 配置与数据目录。默认关闭上游自动更新，请从本仓库发布页下载新版本，在新目录解压。压缩包内的 `bin/zed.exe` 是命令行入口。

## 开发

保留上游 Cargo 工作区布局，定制代码直接维护在 `codex-markdown` 分支。

| 路径 | 用途 |
| --- | --- |
| [crates/markdown_preview](crates/markdown_preview) | Markdown 解析、布局与绘制 |
| [crates/ui/locales](crates/ui/locales) | 双语词表、来源和校验脚本 |
| [crates/settings_ui](crates/settings_ui) | 设置页、选项与搜索 |
| [assets/settings/default.json](assets/settings/default.json) | 默认配置 |
| [script/package-codex.ps1](script/package-codex.ps1) | Windows x64 构建与打包 |

按 [上游 Windows 构建指南](https://zed.dev/docs/development/windows) 配置 Rust、Visual Studio C++ 工具链及对应的 Spectre 缓解库、Windows SDK、CMake 和 protoc。使用 Python 3 校验词表。在仓库根目录的 PowerShell 中运行以下命令。

```powershell
python -X utf8 crates/ui/locales/check_zh.py
./script/package-codex.ps1
```

构建使用锁定依赖，下载并校验 ConPTY 和 AMD AGS，在 `dist/` 输出 ZIP 和 SHA-256 文件。若 protoc 无法读取标准定义，请将 `PROTOC_INCLUDE` 指向包含 `google/protobuf` 的目录。仅打包已有的 Release 构建可加 `-SkipBuild`。

## 来源与许可

本项目由社区独立维护，与 Zed Industries 和 OpenAI 无隶属关系。各组件沿用上游许可，见 [GPL](LICENSE-GPL)、[AGPL](LICENSE-AGPL)、[Apache](LICENSE-APACHE) 和各 crate 的清单。部分翻译改编自 [TC999/zed-loc](https://github.com/TC999/zed-loc)，见 [MIT 许可](crates/ui/locales/LICENSE)。
