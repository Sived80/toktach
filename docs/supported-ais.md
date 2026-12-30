# Supported AIs

| AI | ⌨️ Terminal | 🖥️ App | What you see |
|---|:---:|:---:|---|
| **Claude** | ✅ | ✅ 🔗 | 5-hour and weekly limits, tokens, context |
| **OpenAI** (Codex) | ✅ | ✅ | limits, plan, tokens, context |
| **Antigravity** | ✅ | ❌ | limits |
| **Ollama** | ✅ | ✅ | installed models, models in memory |

✅ works right away · 🔗 better when linked · ❌ not available

## Claude

- **Terminal:** TokTach asks Claude Code for your limits, at most every 15 minutes and only after you have used it.
- **App:** you see the last limits the app saved, and how old they are. The app saves them when it starts. If you open its menu near the clock, it also saves them about every 15 minutes for a day. It does not save the reset time.
- **Linked:** limits arrive after every Claude Code answer, reset time included. This works in the terminal and in the app's Code tab. See [Linking Claude](linking-claude.md).
- **Two accounts:** if the terminal and the app use different accounts, each gets its own row.

## OpenAI (Codex)

TokTach asks Codex for your limits every 5 minutes. The terminal version or the app is enough: you don't need both.

Sometimes Codex gives only the weekly limit. The 5-hour one then shows that it is waiting for data.

## Antigravity

TokTach asks the command line program every 5 minutes. The app alone is not enough: reading its limits would need your credentials or a secret code, and TokTach doesn't touch those.

## Ollama

Ollama runs on your PC, so it has no limits. While it is running you see its models, the memory they take and how much of the graphics card they use.

## AIs you are not using

You can hide the AIs you are not using now: those with numbers older than 30 minutes, and Ollama when no model is in memory. They come back when you use them again. An AI with a problem always stays visible.

## How often it asks

| Program | How often |
|---|---|
| Claude Code | at most every 15 minutes, after you use it. If it refuses, TokTach waits three hours |
| Codex and Antigravity | every 5 minutes |

TokTach starts the programs you installed, unmodified. They contact their own service with your account, just as when you open them, and use no tokens.

**Good to know:** the makers of these programs have not approved TokTach. Some of their terms restrict automated access, so a maker could object or limit an account, even if that is unlikely. For Claude you can turn the questions off in the settings, or [link it](linking-claude.md) so that nothing is asked.

Costs are estimates based on public prices, not a bill.
