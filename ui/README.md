# Widget and dashboard

The interface on its own: the docked widget and a full page dashboard in the same style. It draws what it is given and does not know where it comes from. No build step and no dependencies: plain modules and styles.

The preview uses invented data and is not connected to anything.

## See it

```text
python -m http.server 8765 --bind 127.0.0.1 --directory ui
```

Then open /preview/ on that port. The page lets you choose the data and the background; the settings are a column of the dashboard, behind the gear. Opening the file directly does not work: browsers refuse modules without a server.

## Parts

| Folder | Holds | Knows about the page |
|---|---|---|
| src/model | reads the snapshot and the settings, decides what is shown, formats numbers | no |
| src/interaction | when the panel opens, when the clock ticks, keeping the keyboard's place | focus only |
| src/view | builds the docked bar and the pages of the panel, and holds the icons and the logo | yes |
| src/view/blocks | the parts of a provider's page, one file each | yes |
| src/view/dashboard | the sections of the dashboard: quotas, use day by day, models and the column of the settings | yes |
| src/widget.js, src/dashboard.js | put the parts together, one for each view | yes |
| src/source.js | the form of a data source, and one that keeps a snapshot in memory | no |
| src/text.js | every word, in English and Italian | no |
| styles/tokens.css | every colour and measure | |
| styles/base.css | what both views share: text, buttons, lines, dropdowns, marks | |
| styles/widget.css, styles/dashboard.css | the layout of each view | |
| preview | the page above; can be deleted without touching the widget | |

A host uses only what src/index.js exports: createWidget, createDashboard, textFor and createMemorySource. createWidget takes a root element, a source, a text and the settings, and returns update and destroy. Neither view stores anything: the dashboard gives every change of the settings to onSettings, and the host keeps them and calls update of the widget. The settings of the bar and of the panel are a section of their own: while it is open the dashboard dims and onEditing gives the view being changed, bar or panel, then null when it closes. The host shows the real widget over the dashboard, in the part that the settings leave free (--tt-aside, or --tt-above in a narrow window), and holds its panel open with hold. Only the host can apply layer, which says whether the bar stays in front of the other apps or behind them: it owns the window, so in the preview this choice changes nothing. The option about of createDashboard gives the version, the copyright line, the short name of the license and the components of others for the information dialog; without a license the dialog says that it is not chosen yet. The host opens the texts of the licenses in onRead; without it the dialog has no buttons for them. onExport writes the record of events for the reader the user chose, developer or me, and sealsReports says whether the host can close a file for the developer: without it only the second is offered. byHand is the line that links an AI when the user writes it in its settings; the host gives it only when what the line names is there.

## Extend it

- Something new in the panel: a file in src/view/blocks that returns an element, or null when the data has nothing for it, and its name in the BLOCKS list of src/view/provider.js.
- A new setting: a line in src/model/settings.js, its meaning where it is used, its name in src/text.js and its place in GROUPS of src/view/dashboard/settings.js. The column builds its controls itself.
- The dropdowns are the browser's own, drawn like the card where it supports appearance: base-select. They open over the page, so the window of a host must leave room for the list.

## Dashboard

createDashboard takes the source of the widget and a second one, usageSource, for use over time. The widget has the button that opens it only if its host gives onDashboard; the host decides whether that is a new window. Escape and the close button call onClose. Quotas are drawn by the blocks of the panel, so the two always agree.

The record of use, version 1:

```json
{
  "version": 1,
  "currency": "USD",
  "pricesOn": "2026-12-27",
  "euro": { "dollars": 1.0662, "on": "2026-12-29" },
  "days": ["2026-12-26", "2026-12-27"],
  "series": [
    {
      "provider": "example",
      "model": "example-large",
      "input": [1200, 800],
      "output": [300, 250],
      "cached": [9000, null],
      "cost": [0.42, null],
      "unpriced": [0, 3]
    }
  ]
}
```

- Days are calendar days without gaps, at most 92, with at most 64 series. Every list has one value for each day. A record that breaks this is refused whole: leaving out a part would make the totals too low.
- null is not known and is shown as a dash, never as zero. A sum with a part missing is written with ≥. unpriced counts the responses that the cost leaves out.
- input, output and cached do not overlap: cached is what was read from a cache, and input is all the rest, cache writes included.
- cost is an estimate in dollars at the public prices of the day pricesOn, and the page always says so. euro, optional, says how many dollars a euro is worth and on which day: with it the user can see the costs in euros, and the page says the exchange; without it they stay in dollars. provider is the id used in the snapshot, which gives the name and the colour.

## Snapshot, version 1

```json
{
  "version": 1,
  "providers": [
    {
      "id": "example",
      "name": "Example",
      "state": "ready",
      "readAt": 1800000000,
      "limits": [{ "usedPercent": 44, "windowMinutes": 300, "resetsAt": 1800007680 }],
      "context": { "usedPercent": 38, "model": "some-model", "effort": "high" },
      "facts": { "plan": "Plus", "responseSeconds": 1.8, "compactions": 3 }
    }
  ]
}
```

- Instants are Unix seconds. state is ready, no_limit or unavailable.
- family and account are optional, for an AI used here with two accounts: each has a provider, with the same family, which is the id of the first one, and account terminal or app. They share the name, which the views complete, and the colour; the mark of the app is hollow. The use of both is counted under the id of the family.
- problem is optional and says what is wrong: broken_program, no_program, too_long, no_answer, refused, stopped, not_running or no_data; choose is not a fault, and has no warning sign: nothing is asked until the user chooses. It is written in the section of the provider, also beside limits that are still good. An AI with nothing but a problem is only in the dashboard: the compact bar and its panel leave it out, and the panel never adds the words of a problem to its bars. An unavailable provider without a context and without a problem is not shown at all.
- link is optional and says where the limits come from, when the user can choose: `{ "state": "off", "way": "setting" }`. way choice is for an AI that is asked now and then (on) or not at all (off), and can be linked at any time; extension is the same AI once linked; setting is a remedy, offered only beside a problem. state is off, waiting (linked, nothing told yet), on or failed. What is on is listed in the settings, where it is changed. The dashboard calls onLink with the id and connect, disconnect, later, ask or stop, and the next snapshot says how it went.
- runsHere is true for an AI whose models run on this computer. The online ones that work come first, then the online ones with nothing but a problem, then those of this computer; inside a group the order is that of the snapshot.
- context is optional: how full the last conversation is, with its model and effort if known. It is not a quota and has no reset.
- facts are optional. Known are plan, credits, responseSeconds, compactions and version; any other is dropped. The panel shows them only for a provider without limits, and never the credits.
- local is only for an AI that runs on this computer, in place of a quota: `{ "installed": 5, "memoryGigabytes": 16, "loaded": [{ "name": "example-model:8b", "gigabytes": 4.6, "gpuPercent": 100, "unloadsAt": 1800000000 }] }`. Of a model only the name is needed. memoryGigabytes is the memory models can use, that of the graphics card or, without one, of the computer; if it is missing the memory in use has no bar. The two largest in memory are shown, and all of them are counted.
- Over a bar an icon stands for each word, with the word in its tooltip and for a screen reader. An icon is 4 pixels from its value and two signs are 12 apart.
- An AI is at rest when nothing is wrong with it and its numbers were read more than 30 minutes ago, the same moment they fade; one that runs on this computer, when no model is in memory. The setting resting hides it in every view, and it comes back by itself. An AI with a problem is never at rest.
- Docked, the widget shows one limit for each provider: the fullest, the one with the shortest window or the longest, as chosen in the settings. The panel shows them all.
- The panel has one size and one place for every provider. Up to three limits fit; more can be scrolled.
- Every view has the style of the dashboard: raised sheets without borders, the colour of a provider as a small square, and a bar for what is used, which fills from its last value to the new one. The docked bar has the number over a small bar; the panel and the dashboard draw a limit with the same block, src/view/blocks/limits.js.
- In the dashboard the providers always stand one below the other. The whole page stays in one screen from about 700 x 700 pixels, a little more with six providers; use and models are side by side, and beyond eight models the smallest share the last row. Every text of a quota has a place of fixed width. What changes moves from its last value to the new one, and stands still for who asks the system for less motion. The number changes colour only near the limit.
- The tooltip of a limit says in words if the quota lasts. It assumes that use goes on at the average of the window so far. It is an estimate, and it is not given in the first tenth of a window or for an old value.
- After a reset the old percentage disappears; it is never carried over. resetsAt is null when it is not known: with nothing used nobody has begun the window, and there is no reset to show; with something used the source never says it, and a dash takes its place.
- A provider without a percentage says so in words. It never shows zero.
- An unknown version is refused, and the numbers on screen are removed.
- There is no field for tokens or money: those are only in the dashboard.

## Rules checked by tools/check_ui.py

Nothing here names the core, the catalog or a desktop shell, uses the network or storage, or adds a dependency. Nothing in the Rust workspace names this folder. The code that will join the two belongs to neither: it is the host of roadmap step 17.

The options updateSource and onUpdate of createDashboard tell of a newer version of the app. Without them, or while the source gives null, the sign beside the version and the group of the settings do not exist. In the preview the first download fails its check and the second goes well.

The options startupSource and onStartup offer to open the app with the computer. The system knows how it stands, so this is not one of the settings and the default settings do not change it. Without them, or while the source gives null, the choice does not exist.
