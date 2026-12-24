---
version: 1
---

# Sources

Rules stay in `SKILL.md`; each source below keeps one takeaway.

- Anthropic, "Building effective agents": https://www.anthropic.com/research/building-effective-agents (separates workflows from agents; names prompt chaining, routing, parallelization, orchestrator-workers, and evaluator-optimizer).
- Anthropic, "Effective context engineering for AI agents": https://www.anthropic.com/research/effective-context-engineering-for-ai-agents (treats context as a finite, curated resource; covers compaction and subagents).
- Anthropic, "Demystifying evals for AI agents": https://www.anthropic.com/research/demystifying-evals-for-ai-agents (covers task harnesses, deterministic graders, transcript rubrics, and regression suites).
- Anthropic, "Equipping agents for the real world with Agent Skills": https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills (explains the skill folder and progressive disclosure).
- HumanLayer, "12-Factor Agents": https://github.com/humanlayer/12-factor-agents (covers owned context and control flow, contacting humans with tool calls, and launch/pause/resume).
- Zhang et al., "Agentic Context Engineering" (ACE): https://arxiv.org/abs/2510.04618 (uses a generator, reflector, and curator with itemized delta updates and grow-and-refine).
- Shinn et al., "Reflexion": https://arxiv.org/abs/2303.11366 (reflects verbally in episodic memory and bounds the memory).
- Zhou et al., "Self-Evolving Coding Agents": https://arxiv.org/abs/2608.03392 (maps evolution targets and covers feedback reliability, overfitting, reversibility, bloat, cost, and generalization).
- Shah and Kathrotia, "Harnesses That Improve Themselves": https://arxiv.org/abs/2611.22299 (covers editable context, control, action interfaces, and verification; runs diagnose, propose, validate, and deploy with modular validated updates).
- Wang, "Verified Experience and Shared Skills for Safe, Speedy, Self-Evolving Coding Agents": https://arxiv.org/abs/2612.07455 (covers verified experiences, gated admission, and lower model calls).
- "VERSE: Verified Self-Evolving Optimizer for Agent Harnesses": https://arxiv.org/abs/2610.02616 (covers execution-based verification, replaying failures, and tracking regressions).
