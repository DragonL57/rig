<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/public/logo.svg">
    <img src="site/public/logo-light.svg" width="72" height="72" alt="Localix CLI">
  </picture>
</p>

<h1 align="center">Localix CLI（llx）</h1>

<p align="center">
  <strong>轻量、快速的编程智能体，可在终端、编辑器和 CI 中使用</strong>
</p>

<p align="center">
  <a href="README.md">English</a> · 简体中文
</p>

<p align="center">
  单个 Rust 二进制文件，5 到 7 MB，没有后台守护进程。启动 7.1 毫秒即可输入，空闲时占用 14 MB 内存。<br>
  模型由你选择：DeepSeek、OpenRouter、ChatGPT 账号登录，或本机的 Ollama、LM Studio。
</p>

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/demo.gif" alt="llx 修复失败的测试、切换模型、并行运行两个智能体" width="880">
  </a>
</p>

> 本文由维护者借助 AI 翻译，内容以[英文 README](README.md) 为准，详细文档目前只有英文。译文有不通顺的地方，欢迎提 issue 或 PR。

## 快速开始

**1. 安装**（macOS 或 Linux）：

```bash
curl -fsSL https://llx.sh/install | sh
```

也可以用 npm（Node 18+）：`npm i -g @localix-ai/llx`。Windows 版处于测试阶段，安装步骤见 [Windows 说明](docs/install.md#windows)，其他方式见[安装文档](docs/install.md)。

**2. 在项目目录中运行：**

```bash
cd your-project && llx
```

输入 `/login` 选择模型来源，然后直接描述任务，例如“median 的测试失败了，修好它”。`llx doctor` 会检查还缺什么。

## 使用 DeepSeek

llx 直接调用 DeepSeek 官方 API，只需要一个 [API key](https://platform.deepseek.com/)：

```bash
export DEEPSEEK_API_KEY=你的密钥
llx --provider deepseek -m deepseek-flash
```

把 `deepseek-flash` 换成 `deepseek-v4-pro` 即可使用 Pro 模型，`--reasoning max` 使用最高推理强度。也可以在 `/login` 里粘贴密钥，之后不必再设置环境变量。

一次性任务用 `llx exec`，答案单独输出到 stdout，适合脚本：

```bash
llx exec --provider deepseek -m deepseek-flash "找出 src/ 中没有测试的公开函数"
```

使用本机模型时不需要密钥：llx 会找到正在运行的 Ollama、LM Studio 和 `llama-server`。

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/benchmarks.png" alt="llx 与另外七个编程智能体的对比：启动 7.1 ms，内存 14 MB，磁盘 4.7 MB，三项任务共 41 秒、2.2 美分。全部数据见下方表格" width="880">
  </a>
</p>

## 同一模型，同样的任务

八个智能体用 DeepSeek V4.1 Flash（12 月 14 日版）完成三项任务，服务商为 DeepSeek 官方，推理强度为 low。单次运行时间的中位数，2026-12-25（Freehand 和 jcode 为 2026-12-29）：

| 智能体 | 74 次 MCP 服务器调用 | 修复九个错误 | 编写六个模块 | 三项费用 |
| :-- | --: | --: | --: | --: |
| **llx 0.16.0** | **8.0 s** | **18 s** | **14 s** | **2.2¢** |
| OpenCode 2.6.7 | 10 s · 1.3× | 33 s · 1.8× | 48 s · 3.4× | 2.8¢ · 1.3× |
| Claude Code 2.1.358 | 23 s · 2.8× | 39 s · 2.1× | 45 s · 3.1× | 3.3¢ · 1.5× |
| jcode 1.12.0 | 21 s · 2.6× | 44 s · 2.4× | 42 s · 2.9× | 2.9¢ · 1.3× |
| pi 1.11.0 | 30 s · 3.7× | 29 s · 1.6× | 51 s · 3.6× | 2.3¢ · 1.0× |
| Freehand 0.2.1 | 46 s · 5.8× | 37 s · 2.0× | 38 s · 2.6× | **2.2¢** · 1.0× |
| Copilot CLI 1.0.129 | 24 s · 3.0× | 64 s · 3.5× | 55 s · 3.8× | 3.9¢ · 1.8× |
| Codex CLI 0.180.0 | 20 s · 2.5× | 48 s · 2.6× | 122 s · 8.5× | 4.7¢ · 2.1× |

所有运行都成功完成。模型逐词输出，在一次回复里写六个模块，所需时间等于六个模块之和。llx 让模型列出互不依赖的部分，然后[同时完成](docs/tools.md#split)。每个部分都要自己读取文件，按全价计费；但新会话会从上一个会话的[缓存](docs/usage.md#the-prompt-cache)开始，因此 llx 完成三项任务的费用与其他智能体中最便宜的 Freehand 相同。在 `settings.json` 中设置 `"split": false` 可以关闭拆分。

llx 比其他智能体晚九小时测试；Freehand 和 jcode 又比 llx 晚四天，当时没有同时运行 llx，因此无法得知服务商那时的速度。先前与前五个智能体一起测试的旧版 llx，又与 0.16.0 一起重测了一次：三项任务共 82 秒，先前为 78 秒。六个模块变快（47 秒到 42 秒），另外两项变慢（6.7 秒到 8.1 秒，24 秒到 31 秒）。

<sub>每个智能体都使用全新目录和自带的默认设置。MCP 服务器每次调用需要 200 毫秒。Freehand 只有 bash 一个工具：模型编写脚本逐个调用，每次调用都会重新启动服务器（[运行记录](benchmark/compare/2026-12-29-freehand.json)，[jcode 的记录](benchmark/compare/2026-12-29-jcode.json)）。运行次数、方法和全部原始数据见 [benchmark/compare](benchmark/compare/2026-12-25.json) 和 [benchmark](benchmark/README.md#popular-agents-one-model)。</sub>

## 实测数据

Apple M5（macOS 26），启动十次取中位数，不调用模型：llx 测于 2026-12-26，Freehand 测于 2026-12-29，其他测于 2026-12-21。Linux 尚未测量。

| 智能体 | 可以输入 | 空闲内存 | 磁盘占用 |
| :-- | --: | --: | --: |
| **llx 0.16.0** | **7.1 ms** | **14 MB** | **4.7 MB** |
| Codex CLI 0.179.0 | 68 ms | 74 MB¹ | 385 MB |
| jcode 1.11.7 | 154 ms² | 98 MB² | 182 MB |
| Claude Code 2.1.353 | 180 ms | 187 MB | 337 MB |
| Freehand 0.2.1 | 186 ms | 75 MB | 44 MB⁵ |
| pi 1.10.0 | 193 ms | 185 MB | 125 MB³ |
| GitHub Copilot CLI 1.0.129 | 461 ms⁴ | 325 MB | 192 MB |
| OpenCode 1.19.5 | 2,159 ms | 873 MB | 361 MB |

<sub>¹ 不含已在运行的 `app-server` 守护进程。² 共四个进程，每次启动都重启后台服务；服务已运行时为 48 ms。³ 不含 Node.js。⁴ 测于 2026-12-19。⁵ 不含 Python。原始数据和脚本见 [benchmark/weight](benchmark/weight/README.md)。</sub>

表中只有八个智能体。至少有一个未列出的更小的智能体，启动比 llx 更快，内存也更少。

## 它如何工作

llx 让模型循环使用五个工具：`bash`、`apply_patch`、`ask`、`agents` 和 `jobs`；有 MCP 服务器时还有 `mcp`。它通过 shell 阅读、搜索代码和运行检查，用补丁修改文件。

- 如果任务由几个互不依赖的部分组成（模块、失败的测试文件、文档页面），llx 会让对话的多个副本同时完成它们，每个副本由自己的测试检验，最后再检查整体。详见 [split](docs/tools.md#split)。
- 长对话不会因为窗口用完而中断：对话接近上限时，llx 先移走最不需要的内容，并保存在模型可以搜索的文件里，不额外调用模型；也可以让模型自己写摘要。用 `/autocompact` 选择。详见[长对话](docs/usage.md#a-long-conversation)。
- 在你自己电脑上运行的模型只收到约四分之一的提示词，界面会显示它读和写的速度。详见 [lean 模式](docs/usage.md#the-lean-way)。
- 模型能直接看到工具返回的图片和 PDF：MCP 服务器的截图、项目里的图表。每张图片按模型看得清的尺寸给出，整页长截图分成几段，很多图片拼在一张编号的图上。详见[图片与 PDF](docs/tools.md#pictures-and-pdfs)。
- 命令默认在操作系统沙箱中运行，不能联网。macOS 上只能写入项目目录（不包括 `.git`）；Linux 上命令只读，文件修改通过补丁完成；Windows 没有可用的沙箱，每条命令都会先询问。详见[模式与信任](docs/modes.md)。
- 最多八个智能体同时工作，它们是同一进程中的线程，每个约增加 1 MB 内存（[测量方法](README.md#what-each-more-agent-costs)）。
- 在 CI 中，同一个二进制文件可以评审 PR 和 MR、按 JSON Schema 输出结果，并用退出码告诉流水线下一步怎么走。模型密钥会从它运行的每条命令的环境变量中移除。详见 [CI 指南](docs/ci.md)。
- 在 Zed、VS Code 等支持 ACP 的编辑器中，把智能体命令设为 `llx acp` 即可。详见[编辑器设置](docs/editors.md)。

## 什么时候不适合用 llx

- 你想要一个自带浏览器和电脑控制的完整桌面产品：更大的智能体开箱即用的功能更多。
- 你需要在 Windows 上使用沙箱。

## 参与和许可

问题和建议请提交到 [Issues](https://github.com/localixai/localix-cli/issues)，中文即可。贡献代码请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。

llx 以 [MIT 许可证](LICENSE)开源，由 [Localix Lab](https://localix.ai) 开发。
