# 版本记录

## 0.227.1-codex.3

修复 Markdown 预览忽略行内换行标签的问题。表格单元格和正文现在支持 `<br>`、`<br/>`、`<br />` 及大小写变体。连续标签可产生空行，行内代码中的标签仍按原文显示。无需修改现有文档。

Windows x64 版本未经代码签名。退出旧版定制 Zed，完整解压 ZIP 到新目录并运行 Zed.exe。打开 examples/markdown/reading.md，按 Ctrl+Shift+V 可检查表格内换行。

## 0.227.1-codex.2

- Markdown 预览的表格跟随主题，表头加粗，行间保留细横线，移除外框、竖线和交替底色。
- 新增本地 XLSX 只读预览，沿用 Excel 网格，保留行列标识、合并区域、行高、列宽及常用字体、颜色、边框和数字格式。支持切换工作表和复制单个单元格。
- 公式使用已保存的计算结果，缺少结果时显示公式。暂不支持编辑、重算、图表和复杂条件格式。

Windows x64 未签名压缩包。退出旧版定制 Zed，完整解压到新目录，运行 Zed.exe。可打开 examples/markdown/reading.md 并按 Ctrl+Shift+V，或直接打开 examples/xlsx/schedule.xlsx。

## 0.227.1-codex.1

首个 Windows x64 版本，基于 Zed 0.227.1。

- Markdown 预览采用居中阅读栏、分级标题、橙色链接和圆角行内代码，支持浅色和深色主题。
- 新增简体中文界面，覆盖常用菜单、高级设置、搜索、下拉选项和多种动态提示。外部工具输出和部分提示仍可能显示英文。
- 使用独立的 Windows 用户目录，默认关闭上游自动更新。

下载 ZIP 后完整解压，运行根目录的 Zed.exe。打开 examples/markdown/reading.md，按 Ctrl+Shift+V 查看示例。此构建未经代码签名。
