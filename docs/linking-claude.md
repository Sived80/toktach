# Linking Claude

Linking gives you fresher limits. A small extension saves them each time Claude Code answers, and TokTach reads them from there instead of asking.

You do it once, in one of two ways. The result is the same.

**With the button:** open Settings, Linked, Change, then press Link.

**By hand:** add this to `settings.json`, in the `.claude` folder of your user. If `env` is already there, add only the inner part.

```json
"env": { "CLAUDE_CODE_PLUGIN_DIRS": "~/AppData/Local/TokTach/claude-extension" }
```

Then restart Claude Code. If you built TokTach yourself, use the path of `extension/claude` instead.

## Undoing it

Press Unlink in the settings, or delete the line. Uninstalling TokTach removes what the button added, but not a line you wrote yourself.

Once unlinked, TokTach goes back to asking Claude Code after you use it.
