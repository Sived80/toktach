//! The last resort for the limits of an AI whose program stops answering the question: its program
//! is made to tell them by itself, into one small file read like any other snapshot.
//!
//! Nothing here happens without the user asking for it, and all of it can be taken back. Codex
//! needs none: it already writes its limits in its logs.

use crate::files::{open_regular, write_whole};
use monitor_core::question::Question;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const EXTENSION: [(&str, &str); 3] = [
    (
        ".claude-plugin/plugin.json",
        include_str!("../../../extension/claude/.claude-plugin/plugin.json"),
    ),
    (
        "hooks/hooks.json",
        include_str!("../../../extension/claude/hooks/hooks.json"),
    ),
    (
        "hooks/register.js",
        include_str!("../../../extension/claude/hooks/register.js"),
    ),
];
/// Claude loads by itself what is in this folder: its settings are not touched.
const EXTENSION_DIR: &str = ".claude/skills/toktach-limits";
const LINE_SETTINGS: &str = ".gemini/antigravity-cli/settings.json";
const LINE_KEY: &str = "statusLine";
/// How this program is started by the status line, and how such a line is known as ours.
pub const TELL: [&str; 2] = ["tell", "antigravity"];
const MAX_BYTES: u64 = 1024 * 1024;
/// A long answer is written in the logs some time before its end, when the limits are told.
const LATE: i64 = 300;

/// How the program of an AI is made to tell its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// An extension in the folder of the program.
    Extension,
    /// One entry in the settings of the program, which gives its state to a command.
    Setting,
}

impl Way {
    pub fn name(self) -> &'static str {
        match self {
            Self::Extension => "extension",
            Self::Setting => "setting",
        }
    }
}

/// The line that links Claude when the user writes it in ~/.claude/settings.json by hand. `folder`
/// has the extension carried by this program; one outside the home could go away, so it has none.
pub fn by_hand(home: &Path, folder: &Path) -> Option<String> {
    // The system can give one of the two in another form.
    let (home, folder) = (home.canonicalize().ok()?, folder.canonicalize().ok()?);
    let inside = folder.strip_prefix(home).ok()?.to_str()?;
    let place = Value::from(format!("~/{}", inside.replace('\\', "/")));
    let is_there = folder.join(EXTENSION[0].0).is_file();
    is_there.then(|| format!(r#""env": {{ "CLAUDE_CODE_PLUGIN_DIRS": {place} }}"#))
}

pub fn way_of(question: Question) -> Option<Way> {
    match question {
        Question::ClaudeUsage => Some(Way::Extension),
        Question::AntigravityUsage => Some(Way::Setting),
        Question::CodexLimits => None,
    }
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The text of a small file; an empty one when there is none.
fn text_of(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    match open_regular(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
        Ok((_, length)) if length > MAX_BYTES => return Err(invalid("too long")),
        Ok((file, _)) => {
            file.take(MAX_BYTES).read_to_string(&mut text)?;
        }
    }
    Ok(text)
}

fn object_of(text: &str) -> io::Result<Map<String, Value>> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(text) {
        Ok(Value::Object(found)) => Ok(found),
        _ => Err(invalid("not an object")),
    }
}

fn remove(path: &Path) -> io::Result<()> {
    let gone = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match gone {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Where each entry of the outer object begins and ends, commas left out. The text is good JSON.
fn entries_of(text: &str) -> Vec<(usize, usize)> {
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    let (mut begin, mut found) = (0, Vec::new());
    for (at, letter) in text.char_indices() {
        if quoted {
            quoted = escaped || letter != '"';
            escaped = !escaped && letter == '\\';
            continue;
        }
        let ends = depth == 1 && matches!(letter, ',' | '}');
        if ends {
            found.push((begin, at));
        }
        match letter {
            '"' => quoted = true,
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            _ => {}
        }
        if ends || (depth == 1 && letter == '{') {
            begin = at + 1;
        }
    }
    found
}

/// The text without one entry of the outer object, all the rest as the user or the program wrote it.
fn without(text: &str, key: &str) -> String {
    let entries = entries_of(text);
    let name = Value::from(key).to_string();
    let is_it = |(begin, end): &(usize, usize)| text[*begin..*end].trim_start().starts_with(&name);
    let Some(place) = entries.iter().position(is_it) else {
        return text.to_string();
    };
    let (begin, end) = entries[place];
    match entries.get(place + 1) {
        Some((next, _)) => format!("{}{}", &text[..begin], &text[*next..]),
        // The last one takes the comma before it, and leaves the space before the end.
        None => {
            let kept = text[begin..end].trim_end().len() + begin;
            let begin = begin.saturating_sub(usize::from(place > 0));
            format!("{}{}", &text[..begin], &text[kept..])
        }
    }
}

fn with_first(text: &str, key: &str, value: &Value) -> String {
    let entry = format!("\n  {}: {value}", Value::from(key));
    let Some((before, after)) = text.split_once('{') else {
        return format!("{{{entry}\n}}\n");
    };
    let comma = if after.trim_start().starts_with('}') {
        ""
    } else {
        ","
    };
    format!("{before}{{{entry}{comma}{after}")
}

/// The ways of this user and what the front end is started as, for the ones that call it back.
#[derive(Debug, Clone)]
pub struct Links {
    home: PathBuf,
    program: PathBuf,
}

impl Links {
    pub fn new(home: PathBuf, program: PathBuf) -> Self {
        Self { home, program }
    }

    /// The first one is of the program in the terminal; its app can have another account.
    fn told_files(&self, way: Way) -> Vec<PathBuf> {
        let names: &[&str] = match way {
            Way::Extension => &["claude", "claude-app"],
            Way::Setting => &["antigravity"],
        };
        let file = |name| self.home.join(format!(".toktach/{name}-limits.json"));
        names.iter().map(file).collect()
    }

    fn forget_told(&self, way: Way) -> io::Result<()> {
        self.told_files(way)
            .iter()
            .try_for_each(|file| remove(file))
    }

    fn line(&self) -> Value {
        let [verb, ai] = TELL;
        let command = format!("\"{}\" {verb} {ai}", self.program.display());
        // The line the program draws by itself stays: ours is empty.
        json!({"type": "command", "command": command, "stack_with_default": true})
    }

    fn is_ours(line: &Value) -> bool {
        let command = line["command"].as_str().unwrap_or("");
        command.ends_with(&format!("\" {}", TELL.join(" ")))
    }

    pub fn is_linked(&self, way: Way) -> bool {
        match way {
            Way::Extension => self.home.join(EXTENSION_DIR).join(EXTENSION[0].0).is_file(),
            Way::Setting => {
                let settings = text_of(&self.home.join(LINE_SETTINGS));
                let settings = settings.and_then(|text| object_of(&text));
                settings.is_ok_and(|found| found.get(LINE_KEY).is_some_and(Self::is_ours))
            }
        }
    }

    /// False when the user already has there something of their own, which stays.
    pub fn is_free(&self, way: Way) -> bool {
        let settings = || object_of(&text_of(&self.home.join(LINE_SETTINGS))?);
        way == Way::Extension
            || settings().is_ok_and(|found| found.get(LINE_KEY).is_none_or(Self::is_ours))
    }

    /// The program of the AI tells what it does: it has told something since it was linked, and
    /// again after its last use. A session opened before the link says nothing.
    pub fn has_told(&self, way: Way, used: Option<i64>) -> bool {
        self.told_files(way).iter().any(|file| {
            let written = fs::metadata(file).and_then(|about| about.modified());
            let Ok(written) = written else {
                return false;
            };
            let at = written.duration_since(UNIX_EPOCH).unwrap_or_default();
            used.is_none_or(|used| used <= at.as_secs() as i64 + LATE)
        })
    }

    /// Change one entry of the settings of a program. What is written is read again first: if
    /// anything else had changed, or if the user has a line of their own, nothing is.
    fn change_line(&self, line: Option<&Value>) -> io::Result<()> {
        let path = self.home.join(LINE_SETTINGS);
        let text = text_of(&path)?;
        let mut wanted = object_of(&text)?;
        if wanted.get(LINE_KEY).is_some_and(|old| !Self::is_ours(old)) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        wanted.remove(LINE_KEY);
        let mut changed = without(&text, LINE_KEY);
        if let Some(line) = line {
            wanted.insert(LINE_KEY.to_string(), line.clone());
            changed = with_first(&changed, LINE_KEY, line);
        }
        if object_of(&changed)? != wanted {
            return Err(invalid("not changed as wanted"));
        }
        if changed == text {
            return Ok(());
        }
        write_whole(&path, changed.as_bytes())
    }

    fn put(&self, way: Way) -> io::Result<()> {
        match way {
            Way::Extension => EXTENSION.iter().try_for_each(|(name, text)| {
                let path = self.home.join(EXTENSION_DIR).join(name);
                write_whole(&path, text.as_bytes())
            }),
            Way::Setting => self.change_line(Some(&self.line())),
        }
    }

    /// Old numbers go away first, so that the first new ones are known as such.
    pub fn connect(&self, way: Way) -> io::Result<()> {
        self.forget_told(way)?;
        self.put(way)
    }

    pub fn disconnect(&self, way: Way) -> io::Result<()> {
        match way {
            Way::Extension => remove(&self.home.join(EXTENSION_DIR))?,
            Way::Setting => self.change_line(None)?,
        }
        self.forget_told(way)
    }

    /// This program is going away: nothing may go on calling it. The line of another copy stays.
    pub fn leave(&self) -> io::Result<()> {
        let settings = text_of(&self.home.join(LINE_SETTINGS)).and_then(|text| object_of(&text));
        let calls_this = settings.is_ok_and(|found| {
            found.get(LINE_KEY).map(|line| &line["command"]) == Some(&self.line()["command"])
        });
        // Neither may keep the other from being taken back.
        let extension = self.disconnect(Way::Extension);
        let line = if calls_this {
            self.disconnect(Way::Setting)
        } else {
            Ok(())
        };
        extension.and(line)
    }

    /// What was put by another version, or from another folder, is put again.
    pub fn refresh(&self, way: Way) -> io::Result<()> {
        if self.is_linked(way) {
            self.put(way)
        } else {
            Ok(())
        }
    }

    /// Keep the limits in what the status line is given, and nothing else of it.
    pub fn tell(&self, state: impl Read, now_unix: i64) -> io::Result<()> {
        let state: Value = serde_json::from_reader(state.take(MAX_BYTES))?;
        let quota = state["quota"].as_object().into_iter().flatten();
        let good = quota.filter(|(_, one)| one["remaining_fraction"].is_number());
        let limits: Map<String, Value> = good
            .map(|(id, one)| {
                let kept = json!({"remaining_fraction": one["remaining_fraction"], "reset_time": one["reset_time"]});
                (id.clone(), kept)
            })
            .collect();
        if limits.is_empty() {
            return Ok(());
        }
        let told = json!({"at": now_unix * 1_000, "quota": limits});
        let files = self.told_files(Way::Setting);
        files
            .iter()
            .try_for_each(|file| write_whole(file, told.to_string().as_bytes()))
    }
}

/// The link of an AI whose limits come from what its app keeps: whether its program is asked does
/// not matter to who has only the app, and the extension is still there to choose.
pub fn told_by_app(link: Value) -> Value {
    if link["way"] == "choice" && link["state"] != "failed" {
        json!({"state": "on", "way": "app"})
    } else {
        link
    }
}

/// What the user can do with the other way to the limits of an AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Connect,
    Disconnect,
    Later,
    /// Ask the program every now and then.
    Ask,
    /// Ask it nothing more.
    Stop,
}

impl Wish {
    pub fn name(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Disconnect => "disconnect",
            Self::Later => "later",
            Self::Ask => "ask",
            Self::Stop => "stop",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "connect" => Some(Self::Connect),
            "disconnect" => Some(Self::Disconnect),
            "later" => Some(Self::Later),
            "ask" => Some(Self::Ask),
            "stop" => Some(Self::Stop),
            _ => None,
        }
    }
}

/// The ways of every AI, and when to offer them: an entry in the settings of a program only to who
/// needs it, the extension always, as the user chooses between it and the questions.
#[derive(Debug)]
pub struct Offers {
    links: Links,
    /// The ways the user put off, with the failures of the question at that moment.
    put_off: HashMap<Question, u32>,
    /// The ways that could not be put or taken back.
    broken: HashSet<Question>,
}

impl Offers {
    /// The ways the user already chose are put again, as they can be of another version.
    pub fn new(links: Links) -> Self {
        let fails =
            |question: &Question| way_of(*question).is_some_and(|way| links.refresh(way).is_err());
        Self {
            broken: Question::ALL.into_iter().filter(fails).collect(),
            links,
            put_off: HashMap::new(),
        }
    }

    /// `need` says how many times a question that does not work has failed.
    pub fn follow(&mut self, question: Question, wish: Wish, need: Option<u32>) {
        let Some(way) = way_of(question) else {
            return;
        };
        let done = match wish {
            // Not about the link.
            Wish::Ask | Wish::Stop => return,
            Wish::Connect => self.links.connect(way),
            Wish::Disconnect => self.links.disconnect(way),
            Wish::Later => {
                self.put_off.insert(question, need.unwrap_or(0));
                Ok(())
            }
        };
        self.broken.remove(&question);
        if done.is_err() {
            self.broken.insert(question);
        }
    }

    /// False when what the program tells by itself is enough, so that it is asked nothing: it is
    /// linked, or it has told something since it was last `used`, as with a link made by hand.
    pub fn leaves_asking(&self, question: Question, used: Option<i64>) -> bool {
        let links = &self.links;
        let tells = |way| links.is_linked(way) || links.has_told(way, used);
        !way_of(question).is_some_and(|way| way == Way::Extension && tells(way))
    }

    /// `{"state", "way"}`; nothing when there is nothing to choose. `used` is when the AI was last
    /// used here, `asks` whether the user lets its program be asked. The way `choice` is that of an
    /// AI not linked whose user can choose: its state is `on` while it is asked.
    pub fn link_of(
        &self,
        question: Question,
        need: Option<u32>,
        used: Option<i64>,
        asks: bool,
    ) -> Option<Value> {
        let way = way_of(question)?;
        if way == Way::Extension && !self.links.is_linked(way) {
            let state = if self.broken.contains(&question) {
                "failed"
            } else if asks {
                "on"
            } else {
                "off"
            };
            return Some(json!({"state": state, "way": "choice"}));
        }
        let state = if self.broken.contains(&question) {
            "failed"
        } else if self.links.is_linked(way) {
            if self.links.has_told(way, used) {
                "on"
            } else {
                "waiting"
            }
        } else if need? == *self.put_off.get(&question).unwrap_or(&0) || !self.links.is_free(way) {
            return None;
        } else {
            "off"
        };
        Some(json!({"state": state, "way": way.name()}))
    }
}
