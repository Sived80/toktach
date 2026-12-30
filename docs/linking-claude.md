# Linking Claude

A small extension of Claude Code, in extension/claude, writes the limits in a file each time Claude answers. TokTach reads that file and asks nothing. It is made once, in one of two ways with the same result:

- With the button: Settings, Linked, Change, then Link.
- By hand, in place of the button: this line in the file settings.json, in the folder .claude of the user. If env is already there, only what is inside it is added.

```json
"env": { "CLAUDE_CODE_PLUGIN_DIRS": "~/AppData/Local/TokTach/claude-extension" }
```

Then Claude Code is opened again. The folder is the one of the installed program; who builds it from the source writes the path of extension/claude. To undo it, press Unlink in the settings, or take the line away: uninstalling removes what the button did, not a line written by hand. Without the extension the questions start again after the next use.
