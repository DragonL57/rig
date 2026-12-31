<h1 align="center">Rig CLI（rig）</h1>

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
  <a href="https://github.com/DragonL57/rig">
    <img src="docs/assets/demo.gif" alt="终端里的 rig：六个智能体同时写六个模块；调用 MCP 服务器 253 次后给出带滑块和实时图表的卡片，按下按钮就修改项目；随后是带公式和表格的总结，以及 rig exec 输出的 JSON" width="880">
  </a>
</p>

<p align="center">
  <sub>rig 0.1.0 与 gpt-6.1-terra 的一次真实会话，等待模型的时间已加速</sub>
</p>

> 本文由维护者借助 AI 翻译，内容以[英文 README](README.md) 为准，详细文档目前只有英文。译文有不通顺的地方，欢迎提 issue 或 PR。

## 快速开始

**1. 安装**（Linux x64）：

```bash
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh
```

Windows x64（PowerShell）：

```powershell
irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex
```

安装详情见[安装文档](docs/install.md)，Windows 步骤见 [Windows 说明](docs/install.md#windows)。

**2. 在项目目录中运行：**

```bash
cd your-project && rig
```

输入 `/login` 选择模型来源，然后直接描述任务，例如“median 的测试失败了，修好它”。`rig doctor` 会检查还缺什么。

## 使用 DeepSeek

rig 直接调用 DeepSeek 官方 API，只需要一个 [API key](https://platform.deepseek.com/)：

```bash
export DEEPSEEK_API_KEY=你的密钥
rig --provider deepseek -m deepseek-flash
```

把 `deepseek-flash` 换成 `deepseek-v4-pro` 即可使用 Pro 模型，`--reasoning max` 使用最高推理强度。也可以在 `/login` 里粘贴密钥，之后不必再设置环境变量。

一次性任务用 `rig exec`，答案单独输出到 stdout，适合脚本：

```bash
rig exec --provider deepseek -m deepseek-flash "找出 src/ 中没有测试的公开函数"
```

使用本机模型时不需要密钥：rig 会找到正在运行的 Ollama、LM Studio 和 `llama-server`。

rig 0.2.3 尚无基准测试记录；运行方法见 [Benchmark](benchmark/README.md)。

## 它如何工作

rig 让模型循环使用八个工具：`bash`、`apply_patch`、`ask`、`agents`、`jobs` 和 Exa 的 `web_search`、`web_fetch`、`find_similar`（需要 `EXA_API_KEY`）；有 MCP 服务器时还有 `mcp`。它通过 shell 阅读、搜索代码和运行检查，用补丁修改文件。

围绕模型，rig 按五个职责组织：计划、执行、反思、记忆和控制。新增的可选部分不增加工具，仍通过 `bash` 或命令行开关使用：

- `--control` 用状态机约束工具调用：计划阶段只读，执行阶段才修改，离开工作区的改动前必须先检查；连续三次检查结果中的失败数不变时回到计划，再次停滞则向你提问。状态转换写入会话文件，`rig resume` 会据此恢复状态。
- `--plan` 在全新上下文中起草两级计划并在执行前校验（有问题时只修复一次），再按依赖逐波执行：只读步骤并行、改动经闸口串行并核对 `DONE:` 步骤编号；计划作为工作文件保存在会话目录供你查看，每一波则把计划文本作为带标记的数据送给模型（会话目录是私有的，模型无法读取该文件）。进度停滞时重新规划，最多两次后向你提问。
- `--review` 让一个全新上下文的模型对照目标与检查报告评审已完成的工作，只把有具体依据的问题作为后续任务送回一次。
- 每个阶段内部并行处理互不依赖的工作，不增加阶段：常驻上下文给出五个职责和 `spec/` 的有界指针，`agents` 的 `split` 与 `spawn` 在同一回复里并行处理不同文件的改动、读取和检查，`--review` 并行运行三个全新上下文的评审视角（架构、正确性、安全），并在同样的两轮内合并有依据的问题。
- `rig plan validate|ready|detail|replan` 校验计划文件（JSON 或 Markdown）、列出可并行的步骤、查看当前里程碑，并算出触发重计划后需要改写的部分。
- `rig memory rules|search|write|maintain` 读取项目规则、按范围检索经验、写入一条经验并清理过期条目；外部内容不会被保存为规则。
- `--spec auto|on|off`（默认 `auto`，环境变量 `RIG_SPEC`）先判断目标：提问和查阅直接快速回答，真正的改动则经闸口按五份固定模板初始化 `spec/`（`INDEX.md`、`ARCHITECTURE.md`、`tasks/`、`decisions/`、`research/`），再把未填的 `<...>` 占位符和校验问题作为 `<spec_data>` 数据交给模型。`rig spec init "<title>"`、`rig spec validate` 与 `rig spec new decision|research "<title>"` 可不调用模型手动完成同样的事；`rig spec -C DIR` 指定项目目录。

- 如果任务由几个互不依赖的部分组成（模块、失败的测试文件、文档页面），rig 会让对话的多个副本同时完成它们，每个副本由自己的测试检验，最后再检查整体。详见 [split](docs/tools.md#split)。
- 长对话不会因为窗口用完而中断：对话接近上限时，rig 先移走最不需要的内容，并保存在模型可以搜索的文件里，不额外调用模型；也可以让模型自己写摘要。用 `/autocompact` 选择。详见[长对话](docs/usage.md#a-long-conversation)。
- 在你自己电脑上运行的模型只收到约四分之一的提示词，界面会显示它读和写的速度。详见 [lean 模式](docs/usage.md#the-lean-way)。
- 模型能直接看到工具返回的图片和 PDF：MCP 服务器的截图、项目里的图表。每张图片按模型看得清的尺寸给出，整页长截图分成几段，很多图片拼在一张编号的图上。详见[图片与 PDF](docs/tools.md#pictures-and-pdfs)。
- 只有一种模式，没有审批弹窗。命令默认在操作系统沙箱中运行，不能联网；模型只在需要联网或写入沙箱外时给 `bash` 传 `network: true`，此时命令以你的正常权限在沙箱外运行。Linux 上命令只读，文件修改通过补丁完成；Windows 没有可用的沙箱，命令以你的正常权限运行。详见[沙箱与信任](docs/modes.md)。
- 最多八个智能体同时工作，它们是同一进程中的线程，每个约增加 1 MB 内存（[测量方法](benchmark/weight/README.md#each-more-agent)）。
- 在 CI 中，同一个二进制文件可以评审 PR 和 MR、按 JSON Schema 输出结果，并用退出码告诉流水线下一步怎么走。模型密钥会从它运行的每条命令的环境变量中移除。详见 [CI 指南](docs/ci.md)。
- 在 Zed、VS Code 等支持 ACP 的编辑器中，把智能体命令设为 `rig acp` 即可。详见[编辑器设置](docs/editors.md)。

## 什么时候不适合用 rig

- 你想要一个自带浏览器和电脑控制的完整桌面产品：更大的智能体开箱即用的功能更多。
- 你需要在 Windows 上使用沙箱。
- 你只要最轻的：至少有一个更小的智能体启动更快，内存也更少。

## 参与和许可

问题和建议请提交到 [Issues](https://github.com/DragonL57/rig/issues)，中文即可。贡献代码请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。

rig 以 [MIT 许可证](LICENSE) 开源。
