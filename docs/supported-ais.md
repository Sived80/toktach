# The AIs and what works

| AI | ⌨️ Terminal | 🖥️ App | What you see |
|---|:---:|:---:|---|
| **Claude** | ✅ | ✅ 🔗 | limits of 5 hours and of the week, tokens, context |
| **OpenAI** (Codex) | ✅ | ✅ | limits, plan, tokens, context |
| **Antigravity** | ✅ | ❌ | limits |
| **Ollama** | ✅ | ✅ | models installed and in memory |

✅ by itself · 🔗 better once linked · ❌ not available

## Claude

- Terminal: Claude Code is asked for the limits, at most every 15 minutes and only after you used it.
- App: the last percentages that the app saved on this computer, with their age. The app saves them when it opens and, for a day after you open its menu near the clock, about every 15 minutes. It does not save when the limits start again.
- Linked: the limits come after each response of Claude Code, in the terminal and in the Code tab of the app, with the time when they start again. The link is made once, with the button or by hand: the result is the same, as [Linking Claude](linking-claude.md) tells.
- Two accounts, one in the terminal and one in the app, have a row each.

## OpenAI (Codex)

- Terminal and app: Codex is asked for the limits every 5 minutes. One of the two is enough, because the app carries the same program.
- Sometimes only the limit of the week is given: the one of 5 hours then says that it is waiting for data.

## Antigravity

- Terminal: its command line program is asked every 5 minutes.
- App: alone it is not enough. The ways found need a secret code or your credentials, so they are not used.

## Ollama

- It works on this computer, so it has no limits. Models, memory and use of the graphics card are shown while it is running.

The catalog also describes other services, for which nothing is read yet: an entry in the catalog does not mean that it works.

## The ones not in use

An AI whose numbers are more than 30 minutes old, or Ollama with no model in memory, is not in use now. A setting hides these AIs in every view, and each comes back by itself when it is used again. An AI with a problem stays, so that the problem is seen.

## How often they are asked

TokTach starts the installed programs, unchanged, to ask them for the limits:

| Program | How often, by itself |
|---|---|
| Claude Code | at most every 15 minutes, after it was used; three hours of silence after a refusal |
| Codex and Antigravity | every 5 minutes |

They ask their own service with the account of the user, as they do when they are opened, and no tokens are used. The makers of these programs have not approved TokTach. Some of their terms limit access by automatic means, so a maker could object, or limit an account, however unlikely it is. Who does not want this for Claude chooses otherwise in the settings: nothing is asked any more, or the [link](linking-claude.md) takes its place.

The costs are estimates at the public prices, not a bill.
