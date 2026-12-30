# Privacy

TokTach has no account, no telemetry and no server. It sends no data of the user to its author.

## What it reads

- The logs that the programs of the AIs keep on this computer. It takes instants, counts, limits, plan, effort and names of models. The text of the conversations passes through the reading and is never kept, shown or sent.
- The limits that some of these programs save in a file, and the answers they give when asked. The program asked is the one installed by the user, with its own account: TokTach never reads, keeps or sends credentials.
- The history of the percentages that the app of Claude keeps for itself: only the newest numbers and their time are taken, and not the identifier of the organization beside them.
- For local models, what their service on this computer tells of the models installed and in memory.

## What leaves the computer

- When TokTach asks an installed program for the limits, that program asks its own service, as it does when the user opens it. For Claude the user can turn this off, or link it: then it is asked nothing.
- A build that has an address for its updates, as the installers of the releases do with GitHub, asks it once a day whether there is a newer version. This can be turned off in the settings. As with any request on the network, who answers sees the address of the connection.

Nothing else is sent by TokTach. On Windows its pages are drawn by WebView2, a part of the system with rules of its own; they may load nothing from outside.

## What it writes

| File | What is in it |
|---|---|
| settings.json, in the data folder of the program | the choices of the user |
| read.json and answers.json, in its local data folder | instants, counts, limits, plan, names of models, and one-way marks in place of paths and identities |
| ~/.toktach/events.log and three older ones | what happened, for who looks into a problem: outcomes, percentages and times, masked |
| accounts.json, in its local data folder | the AIs the user wants asked nothing, and those whose two accounts are one |
| ~/.toktach/claude-limits.json and claude-app-limits.json | the last limits of Claude in the terminal and in its app, with the name of the model and the size of its context, only if the user has linked Claude |

These files stay on the computer and can be deleted at any time. A mark cannot be read back, but who already knows a path or an identity can check whether it is there. The report for who looks into a problem is made only when the user asks for it, readable or closed so that only the developer can open it, in the folder of the downloads, and goes nowhere by itself.

A link with Claude or Antigravity changes one entry of that program, after two presses, and is taken back from the settings or when TokTach is removed.

## In the source

Tests use invented data. tools/check_privacy.py looks for personal paths, addresses, credentials and the terms of an optional local list in every file and in the history, without repeating what it finds. tools/package.py keeps the folders of who builds the program out of it.
