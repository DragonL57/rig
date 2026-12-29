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
  单个 Rust 二进制文件，5 到 7 MB，没有后台守护进程。<br>
  模型由你选择：DeepSeek、OpenRouter、ChatGPT 账号登录，或本机的 Ollama、LM Studio。
</p>

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/demo.gif" alt="终端里的 llx：六个智能体同时写六个模块；调用 MCP 服务器 253 次后给出带滑块和实时图表的卡片，按下按钮就修改项目；随后是带公式和表格的总结，以及 llx exec 输出的 JSON" width="880">
  </a>
</p>

<p align="center">
  <sub>llx 0.18.0 与 gpt-6.1-terra 的一次真实会话，等待模型的时间已加速</sub>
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
    <img src="docs/assets/benchmarks.png" alt="llx 与另外七个编程智能体的对比：启动 7.1 ms，内存 14 MB，磁盘 4.7 MB，三项任务共 41 秒、2.2 美分" width="880">
  </a>
</p>

<p align="center">
  <sub>版本、运行记录和测量方法：<a href="benchmark/weight/README.md#what-it-came-to">启动、内存和磁盘</a> · <a href="benchmark/README.md#what-it-came-to">三项任务</a></sub>
</p>

## 它如何工作

llx 让模型循环使用五个工具：`bash`、`apply_patch`、`ask`、`agents` 和 `jobs`；有 MCP 服务器时还有 `mcp`。它通过 shell 阅读、搜索代码和运行检查，用补丁修改文件。

- 如果任务由几个互不依赖的部分组成（模块、失败的测试文件、文档页面），llx 会让对话的多个副本同时完成它们，每个副本由自己的测试检验，最后再检查整体。详见 [split](docs/tools.md#split)。
- 长对话不会因为窗口用完而中断：对话接近上限时，llx 先移走最不需要的内容，并保存在模型可以搜索的文件里，不额外调用模型；也可以让模型自己写摘要。用 `/autocompact` 选择。详见[长对话](docs/usage.md#a-long-conversation)。
- 在你自己电脑上运行的模型只收到约四分之一的提示词，界面会显示它读和写的速度。详见 [lean 模式](docs/usage.md#the-lean-way)。
- 模型能直接看到工具返回的图片和 PDF：MCP 服务器的截图、项目里的图表。每张图片按模型看得清的尺寸给出，整页长截图分成几段，很多图片拼在一张编号的图上。详见[图片与 PDF](docs/tools.md#pictures-and-pdfs)。
- 命令默认在操作系统沙箱中运行，不能联网。macOS 上只能写入项目目录（不包括 `.git`）；Linux 上命令只读，文件修改通过补丁完成；Windows 没有可用的沙箱，每条命令都会先询问。详见[模式与信任](docs/modes.md)。
- 最多八个智能体同时工作，它们是同一进程中的线程，每个约增加 1 MB 内存（[测量方法](benchmark/weight/README.md#each-more-agent)）。
- 在 CI 中，同一个二进制文件可以评审 PR 和 MR、按 JSON Schema 输出结果，并用退出码告诉流水线下一步怎么走。模型密钥会从它运行的每条命令的环境变量中移除。详见 [CI 指南](docs/ci.md)。
- 在 Zed、VS Code 等支持 ACP 的编辑器中，把智能体命令设为 `llx acp` 即可。详见[编辑器设置](docs/editors.md)。

## 什么时候不适合用 llx

- 你想要一个自带浏览器和电脑控制的完整桌面产品：更大的智能体开箱即用的功能更多。
- 你需要在 Windows 上使用沙箱。
- 你只要最轻的：至少有一个更小的智能体启动更快，内存也更少。

## 参与和许可

问题和建议请提交到 [Issues](https://github.com/localixai/localix-cli/issues)，中文即可。贡献代码请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。

llx 以 [MIT 许可证](LICENSE)开源，由 [Localix Lab](https://localix.ai) 开发。
