# AI catalog: schema and rules

The catalog is data: one JSON file per provider in `catalog/`. Detection uses `detect`; planning ranks `routes`. Validate with `python tools/check_catalog.py`, backed by `tests/test_catalog.py`.

## Entry fields

`schema_version` (1), `id` (kebab-case), `name`, unique `common_use_rank`, `category` (assistant | coding-tool | api | local), `detect{executables, paths, env_names, local_ports, processes}`, and `routes[]`.

Detection checks presence only. It never reads credential contents or environment variable values.

## Route fields

- `id`: `<provider-id>-<name>`.
- `source_level`: L1 official API with a key; L2 read-only local data; L3 an installed CLI or application session, requiring consent and a declared terms risk.
- `effort`: A automatic; B one consent; C paste a key; D guided setup; E fully manual.
- `auth`: none | api_key | admin_key | session | oauth. `official` identifies an API documented by its provider. Also declare `consent_required` and `terms_risk` (none | low | medium | high | unknown).
- `provenance`: measured | estimated | absent. `status`: first_round | later | excluded; exclusions explain the reason in `notes`.
- `hosts`: exact hostnames for the network exit, without schemes or paths. Also declare `endpoints` (for example, GET /path), `measures`, `verified_at`, `confidence` (high | medium | low | unverified), and `notes`.

Optional executable-read fields are `port` (1-65535, used for unencrypted loopback routes) and `reads`, a list of `{endpoint, recipe}` objects. The endpoint must be listed in `endpoints`: GET with a plain path, without a complete URL, query or fragment. Recipes use `id` and `fields`, with the limits in `crates/core/src/recipe.rs`.

A JSON pointer may contain `*` as a whole segment to address all array elements, including nested arrays. The `count`, `sum`, `texts`, `numbers` and `instants` transforms require a wildcard, and wildcard paths require one of those transforms; the last three give each value, in order. The interface shows the models of a local program from the readings `installed`, `model_names`, `model_bytes`, `model_gpu_bytes` and `model_unloads_at`. Missing arrays, missing selected fields or non-numeric sum members yield an absent result; an empty array yields zero. Rust tests load the real catalog with the runtime interpreter. Routes needing credentials or consent do not declare executable reads until an authorized execution path is implemented.

## Local logs

A read can be a local log instead of a request: `{jsonl, sums, limits}`, with at least one of the last two. A route has requests or local logs, never both.

- `jsonl.id`: the name shown in the output in place of the folder.
- `jsonl.dir`: `~/` and plain folder names, without parent segments, wildcards or variables. It must be one of the `detect` paths or be inside one.
- `jsonl.file`: `*.jsonl` or one exact name. Folders are searched down to four levels; links are not followed.
- `jsonl.time`: pointer to the time of a row.
- `jsonl.identity`: one to four pointers that together identify an event; `identity_scope` is `all` when the identity is unique across files, `file` when it is unique in one file only.
- `sums.windows`: one to four rolling windows in seconds, at most 31 days. `sums.fields`: `{name, json}` pairs, each added on its own and never with another one.
- `sums.cost` asks for an estimated cost: `{model, only, prompt}`. `model` points to the name of the model; `only`, optional, is the filter that rows with the listed prices pass; `prompt` names the fields that together are the length of the prompt. A field that is already part of another says so with `inside`, one level deep. The route then has `prices`: `{currency, verified_at, models}`, in dollars for a million tokens, where each model has `rates` by field name and an optional `long`, `{above, rates}`, for whole requests with a longer prompt. A field that is not inside another needs a rate; one inside another without a rate is only a detail. Each response is priced alone. One with an unknown model, a missing number or parts larger than their whole has no price: it is counted as `responses_without_price` and never taken as free. The model name is matched exactly.
- `counts_as`, optional in a field of `sums.fields`: `input`, `output` or `cached`. With it the rows are also split by calendar day and model, for as many days as the front end asks. The three amounts never overlap: a field inside another one leaves the amount of that one. Then every field that is not inside another needs it, and the route needs `sums.cost`, which says where the model is. A row that lacks one of the numbers makes that amount of the day unknown.
- `limits`: one to four limits `{id, used_percent, window_minutes, resets_at}`, with an optional `only`. `left_fraction`, what is left from 1 to 0, can take the place of `used_percent`. The last three are pointers to the used percentage from 0 to 100, the length of the window in minutes and the instant of the reset. Each limit is taken whole from the newest row that mentions it, among files changed in the last seven days or in the longest window. It is absent when that row has no usable percentage or reset, or when the reset has passed; a reset that is null with nothing used is a window nobody has begun, good for its own length from the time it was read; an older row never takes its place. A `resets_at` that is `null` in the catalog says that the source never tells it: the limit, whose length must then be a whole number, is good for that length from the time it was read. A length that cannot be read is unknown; a length that is always the same can be a whole number in place of the pointer. The time of the row is the time the limit was read. `only` is `{json, equals}`: the limit looks only at rows with exactly that text at that pointer, for logs that mix several limits.

- `context`, optional: how full the last conversation is, `{used, size, model, effort, not_when, other_account}`, all pointers but the last, and only `used` is required; it can be a list, whose numbers are added. `used` and `size` are tokens of one row; without `size` the percentage needs an answer, see below, that gives the size for the same model; the model and the effort are the last ones named in the same file. A file with something at `not_when`, such as the mark of a helper started by another conversation, is left out. The file with the newest row wins. `other_account` is `{json, equals}`, as in `only`: a row with that text is an answer to an account that is not the one of the limits. It fills the context of that account, and it does not say that the limits have moved.
- `plan`, optional: pointer to the plan of the account; the newest row wins. Model, effort and plan are shown only when they are plain names.

When a source writes a running total next to the value of each event, add the value of the event and use the running total as the identity. A source with only a running total is not supported.

A read can also be a snapshot: `{snapshot, limits}`, one JSON file in which a program keeps the present limits. `snapshot.id`, `snapshot.dir` and `limits` follow the rules above. `file` is one exact `.json` name; a name that suggests credentials is refused, and so is a hidden one. The one exception is `dir` `~` alone: then the file, hidden or not, must be exactly one of the `detect` paths. `time` points to the instant that program read the limits, never the time of the file; `time_in`, optional, is `milliseconds` when that instant is such a number. `items` is an optional pointer to a list: the pointers of the limits then start from one item, and `only` chooses it. `newest_of`, in place of `items`, is a pointer to a history: `time` and every other pointer then start from its item with the last instant, and the others are not looked at. `written_by` names the other program that writes the file and is required when the folder is not one of the `detect` paths, so that its folder never counts as presence of the AI. `context`, optional, is `{model, size}`, as in an answer, see below. `other_account`, optional, is `true` for a file of the account that the logs mark with the `other_account` of the context: its limits never mix with those of the entry and do not say when to ask. A file that is not there leaves the limits absent; one over 4 MiB or not JSON is an error. Only the declared pointers are read, and nothing else in the file is kept or shown. A route can have logs and snapshots together.

A read can also be the answer of an installed program: `{answer, limits}`. `answer.question` is one of `claude-usage`, `codex-limits` and `antigravity-usage`; what is started and with which arguments is written in the code, never in the catalog. `answer.id` is the name shown, `items` works as in a snapshot, `plan`, optional, points to the plan of the account, and `context`, optional, is `{model, size}`: a model and the size of its context, the first that is there when `size` is a list. When a program gives several replies, the document is their list. The limits are as of the moment of the answer. The programs are asked only when the front end wants it; without an answer the read says nothing. When two sources give a limit with the same window, the one read last is shown.

A route with local files is level L2 and has no hosts, port, endpoints, key or consent. Its sums are shown as estimated; limits are the ones the service gave when the row was written. All names a log can print must differ. A field no row has is absent, not zero. A row without one of the numbers, or with something that is not a whole count from zero up, is reported next to the sums and adds nothing for that number. Names use lowercase letters, digits, `_` and `-`. Unknown keys are errors.

## Tested constraints

- Effort A requires no consent, no authentication and loopback hosts only.
- L3 requires consent and a terms risk other than none.
- Measured L1 sources must be official. Effort C means a regular API key.
- First-round network routes declare their hosts. No secrets, impersonated client identities or `user_agent` keys.
- The catalog envelope tolerates unknown fields for forward compatibility; executable recipes have their own strict parser.
- The earlier first-round shortlist is claude, antigravity, copilot, ollama and openrouter. A shortlist entry does not imply a completed integration.

## Extension

Adding a provider means adding `catalog/<id>.json` and rerunning validation. User entries in `catalog/user/<id>.json` are intended to override matching built-in IDs, using the same schema; runtime loading of user overrides is not implemented yet. `_template.json` is the starting point for manual definitions.

Additional providers and local-compatible servers require research using official sources before inclusion.

## Names shown

An interface shows `name` without the part in brackets, and lists the entries by `common_use_rank`.
