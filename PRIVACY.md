# Privacy

TokTach has no account, no telemetry and no server. It never sends your data to its author.

## What it reads

- **The logs of your AI programs.** It takes times, token counts, limits, plan, effort and model names. Your conversations are in those logs too: TokTach goes through them to find the numbers, but never keeps, shows or sends the text.
- **Your limits,** from files these programs save or from what they answer. It asks the programs you installed, which use your account. TokTach never reads your credentials.
- **The limits saved by the Claude app.** It takes only the latest numbers and their time, not the organization ID stored next to them.
- **Ollama,** for the models you have installed and in memory.

## What goes online

- **Your AI programs.** When TokTach asks them for your limits, they contact their own service, as they do when you open them. For Claude you can turn this off, or link it.
- **Updates.** Once a day TokTach asks GitHub for a new version. You can turn this off. As with any website, GitHub sees your IP address. If you built TokTach yourself, it doesn't ask.

TokTach sends nothing else. On Windows its window uses WebView2, a part of the system with its own rules. Its pages can't load anything from the internet.

## What it saves

| File | Content |
|---|---|
| `settings.json`, in the app's data folder | your settings |
| `read.json` and `answers.json`, in its local data folder | times, counts, limits, plan and model names. Paths and identities become one-way codes |
| `accounts.json`, in its local data folder | which AIs not to ask, and which accounts are the same |
| `~/.toktach/events.log` and three older ones | what happened, to help solve problems. Personal details are masked |
| `~/.toktach/claude-limits.json` and `claude-app-limits.json` | the latest Claude limits, model and context size. Only if you linked Claude |

These files stay on your PC and you can delete them at any time. A one-way code can't be turned back into a path or an identity, but someone who already knows one could check whether it is there.

## Problem reports

A report is made only when you ask for it, and saved in your downloads. You choose whether it is readable or encrypted so that only the developer can open it. TokTach never sends it: that is up to you.

## Changes to other programs

Linking Claude or Antigravity changes one setting of that program, and only after you confirm. You can undo it in the settings, and uninstalling TokTach undoes it too.

## In the source code

Tests use invented data. `tools/check_privacy.py` looks for personal data and credentials in every file and in the history.
