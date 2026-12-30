<p align="center"><img src="assets/icon.svg" width="112" height="112" alt="TokTach icon"></p>

<h1 align="center">TokTach</h1>

<p align="center"><b>See how much of your AI subscriptions is left, at a glance.</b><br>
Claude, Codex, Antigravity and Ollama in one small bar on the side of your screen.</p>

<p align="center">
<img src="assets/pictures/badges/system.svg" alt="System: Windows">
<img src="assets/pictures/badges/account.svg" alt="Account: none">
<img src="assets/pictures/badges/credentials.svg" alt="Credentials: never read">
<img src="assets/pictures/badges/telemetry.svg" alt="Telemetry: none">
<img src="assets/pictures/badges/license.svg" alt="License: GPL-3.0">
</p>

<p align="center">
<a href="#install">Install</a> · <a href="#works-with">Works with</a> · <a href="#your-data">Your data</a> · <a href="#learn-more">Learn more</a>
</p>

![Four views in turn, with invented data: the dashboard with quotas, use and models; the bar at the top with its panel open; the bar on the right side; the settings](assets/pictures/slides.svg)

## Why TokTach

![At a glance: session and week, always in sight. In time: it tells if you are going too fast. In detail: tokens and estimated cost by day and by model. Your way: any side of the screen, in dollars or euros](assets/pictures/features.svg)

## Make it yours

![The bar in six pairs of choices, one after the other: small, normal or large; numbers, bars or both; names on or off; one quota or all; every AI or only those in use; on the top, right, bottom or left side](assets/pictures/bar.svg)

![The panel in five: time left, hour or both; with or without the context of the last conversation; normal or large; the warning from 70, 80 or 90 percent; dollars or euros](assets/pictures/panel.svg)

## Install

![Install, for your user only and without administrator rights; open, and it finds by itself the AIs already on the computer; done, with no account to make, no key to paste and nothing to set up](assets/pictures/start.svg)

**[⬇️ Download TokTach for Windows](../../releases/latest)**: take the file that ends in `setup.exe` and open it.

Windows may say that it does not know the program, because the installer has no paid certificate: [what to do](docs/installing.md). It can also be [built from the source](docs/building.md).

## Works with

| AI | ⌨️ Terminal | 🖥️ App | What you see |
|---|:---:|:---:|---|
| **Claude** | ✅ | ✅ 🔗 | session, week, tokens, context |
| **OpenAI** (Codex) | ✅ | ✅ | session, week, plan, tokens, context |
| **Antigravity** | ✅ | ❌ | limits |
| **Ollama** | ✅ | ✅ | models and memory |

✅ by itself · 🔗 better [once linked](docs/linking-claude.md) · ❌ not available · [What works for each AI](docs/supported-ais.md)

## Your data

![It works on your computer, with no server behind it; your data stay there, without telemetry, and passwords and keys are never read; TokTach uses the internet only for its updates; the reports are masked and encrypted, made only if you ask](assets/pictures/data.svg)

The programs of the AIs do their work as always, with your account: TokTach asks them for the limits, without using tokens. Everything is in [PRIVACY.md](PRIVACY.md).

## Learn more

- 🧩 [The AIs and what works](docs/supported-ais.md): what is read for each one, and how often it is asked
- 🔗 [Linking Claude](docs/linking-claude.md): fresher limits, with a button or by hand
- 📦 [Installing](docs/installing.md): the warning of Windows, updates, how to remove it
- 🔒 [Privacy](PRIVACY.md): what is read, written and sent
- 🛠️ [Building](docs/building.md): from the source, with the checks
- 🧭 [Architecture](ARCHITECTURE.md): how the program is made

> [!NOTE]
> TokTach is independent: it is not affiliated with, endorsed or sponsored by the makers of the AIs it shows, who have not approved it. [What this means for your account](docs/supported-ais.md#how-often-they-are-asked).

## License

Copyright (C) 2026 Sived80

TokTach is free software under the GNU General Public License, version 3 only (GPL-3.0-only), without any warranty: the text is in [LICENSE](LICENSE). The components of others keep their own licenses, told in [DEPENDENCIES.md](DEPENDENCIES.md). The names of the AIs belong to their owners, who have no part in this project.
