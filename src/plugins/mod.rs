//! Plugins: folders under `~/.config/koalaty/plugins/`, each with a
//! `plugin.toml`. A plugin adds actions and overlays as the config does, and
//! commands, segments and panels through a program koalaty starts. Nothing
//! of a plugin loads before the user allowed it. See `docs/src/plugins.md`.

pub mod api;
mod commands;
mod glue;
pub mod host;
pub mod panel;
pub mod trust;

use crate::config::{Config, NVIM, Overlay, UserAction};
use crate::keys::{Chord, parse_chord};
use anyhow::{Result, anyhow, bail};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The `api` numbers of a manifest this koalaty loads.
pub const API: std::ops::RangeInclusive<u32> = 0..=0;
pub const MANIFEST: &str = "plugin.toml";
/// The most a plugin's folder may hold, in bytes and in entries. All of it is read for the fingerprint.
const FOLDER_BYTES: u64 = 16 << 20;
const FOLDER_ENTRIES: usize = 2000;

static DISABLED: AtomicBool = AtomicBool::new(false);

/// Turns plugins off for this run, as `--no-plugins` does.
pub fn disable() {
    DISABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    let off = std::env::var("KOALATY_NO_PLUGINS").is_ok_and(|v| !v.is_empty() && v != "0");
    !off && !DISABLED.load(Ordering::Relaxed)
}

/// The folder the plugins are in, beside `config.toml`.
pub fn dir() -> PathBuf {
    crate::config::path().with_file_name("plugins")
}

/// When the program starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// At its first use.
    Lazy,
    /// With koalaty.
    Startup,
}

/// The program behind a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    /// Its argv. A relative first word is in the plugin's folder.
    pub command: Vec<String>,
    pub start: Start,
    /// The events it wants to hear, such as `agent.status`.
    pub events: Vec<String>,
}

/// A row of the palette, in the shape of a Herdr mod's `palette` entry, with koalaty's `key` and `mode`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    /// `<plugin>.<command>` for the plugin's program, else a koalaty command.
    pub command: String,
    pub args: Value,
    pub key: Option<Chord>,
    /// The key also fires in input mode.
    pub any_mode: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Top,
    Bottom,
    Sidebar,
}

/// A piece of a row the program fills with text.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub id: String,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub api: u32,
    pub title: String,
    pub description: String,
    pub version: String,
    pub process: Option<Process>,
    pub palette: Vec<Entry>,
    pub segments: Vec<Segment>,
    /// `[[action]]` and `[[overlay]]` tables, read as the config reads them.
    pub actions: Vec<UserAction>,
    pub overlays: Vec<Overlay>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileManifest {
    api: Option<u32>,
    title: String,
    description: String,
    version: String,
    process: Option<FileProcess>,
    palette: Vec<FileEntry>,
    segment: Vec<FileSegment>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileProcess {
    command: Vec<String>,
    start: Option<String>,
    events: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileEntry {
    title: String,
    command: String,
    args: Option<toml::Value>,
    key: Option<String>,
    mode: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileSegment {
    id: String,
    place: String,
}

/// The fields of a manifest this koalaty reads. Others are for a newer one.
const KNOWN: [&str; 10] =
    ["api", "title", "description", "version", "process", "palette", "segment", "action", "overlay", "link_handlers"];

/// Whether `name` can be a plugin's: lowercase letters, digits and `-`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl Manifest {
    /// Reads a `plugin.toml`. Gives the manifest and what in it was skipped, in words.
    pub fn parse(name: &str, text: &str) -> Result<(Manifest, Vec<String>)> {
        let mut table: toml::Table = toml::from_str(text)?;
        let mut notes: Vec<String> = table
            .keys()
            .filter(|key| !KNOWN.contains(&key.as_str()))
            .map(|key| format!("unknown field `{key}` is ignored"))
            .collect();
        // The config's own parser reads these two, so they mean here what they mean there.
        let mut config = toml::Table::new();
        for key in ["action", "overlay"] {
            if let Some(value) = table.remove(key) {
                config.insert(key.to_string(), value);
            }
        }
        // The built-in Neovim overlay is the config's first. One of the same name would take its place.
        let named_nvim = |overlay: &toml::Value| overlay.get("name").and_then(toml::Value::as_str) == Some(NVIM);
        if config.get("overlay").and_then(toml::Value::as_array).is_some_and(|overlays| overlays.iter().any(named_nvim))
        {
            bail!("an overlay of a plugin cannot be called {NVIM}");
        }
        // The tables are read from a copy, so a line number of that copy would point nowhere: only what is wrong is kept.
        let parsed =
            Config::parse(&toml::to_string(&config)?).map_err(|e| match e.downcast_ref::<toml::de::Error>() {
                Some(toml) => anyhow!("in an [[action]] or [[overlay]]: {}", toml.message()),
                None => e,
            })?;
        let overlays: Vec<Overlay> = parsed.overlays.into_iter().skip(1).collect();
        let file: FileManifest = table.try_into()?;
        let Some(api) = file.api else { bail!("`api` is missing: this koalaty reads api = {}", API.start()) };
        let process = match file.process {
            None => None,
            Some(p) => {
                if p.command.first().is_none_or(|word| word.is_empty()) {
                    bail!("process.command is empty");
                }
                let start = match p.start.as_deref() {
                    None | Some("lazy") => Start::Lazy,
                    Some("startup") => Start::Startup,
                    Some(other) => bail!("process.start is \"lazy\" or \"startup\", not {other:?}"),
                };
                // A program that waits for events has to run to hear them.
                let start = if p.events.is_empty() { start } else { Start::Startup };
                Some(Process { command: p.command, start, events: p.events })
            }
        };
        let mut palette: Vec<Entry> = Vec::new();
        for e in file.palette {
            if e.title.trim().is_empty() || e.command.trim().is_empty() {
                notes.push("a palette entry without `title` or `command` is skipped".into());
                continue;
            }
            let any_mode = match e.mode.as_deref() {
                None | Some("normal") => false,
                Some("any") => true,
                Some(other) => bail!("palette entry {:?}: mode is \"normal\" or \"any\", not {other:?}", e.title),
            };
            let key = match e.key.as_deref() {
                None | Some("") => None,
                Some(spec) => Some(
                    parse_chord(spec).ok_or_else(|| anyhow!("palette entry {:?}: unknown key {spec:?}", e.title))?,
                ),
            };
            let own = e.command.strip_prefix(name).is_some_and(|rest| rest.starts_with('.') && rest.len() > 1);
            if own && process.is_none() {
                bail!("palette entry {:?} runs `{}`, and the plugin has no [process]", e.title, e.command);
            }
            let args = match e.args {
                None => Value::Object(Default::default()),
                Some(args) => serde_json::to_value(args)?,
            };
            if own && args.as_object().is_some_and(|map| !map.is_empty()) {
                notes.push(format!("palette entry {:?}: a command of the plugin takes no `args`", e.title));
            }
            if palette.iter().any(|known| known.command == e.command && known.args == args) {
                notes.push(format!("palette entry {:?} is there twice", e.title));
                continue;
            }
            palette.push(Entry { title: e.title, command: e.command, args, key, any_mode });
        }
        let mut segments: Vec<Segment> = Vec::new();
        for s in file.segment {
            let place = match s.place.as_str() {
                "" | "top" => Place::Top,
                "bottom" => Place::Bottom,
                "sidebar" => Place::Sidebar,
                other => bail!("segment {:?}: place is \"top\", \"bottom\" or \"sidebar\", not {other:?}", s.id),
            };
            if s.id.is_empty() || segments.iter().any(|known| known.id == s.id) {
                bail!("each segment needs an `id` of its own");
            }
            if process.is_none() {
                bail!("segment {:?} needs a [process] to fill it", s.id);
            }
            segments.push(Segment { id: s.id, place });
        }
        let manifest = Manifest {
            api,
            title: file.title,
            description: file.description,
            version: file.version,
            process,
            palette,
            segments,
            actions: parsed.actions,
            overlays,
        };
        Ok((manifest, notes))
    }
}

/// Where a plugin stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// New, or changed since it was allowed. Nothing of it loads before a review.
    Review,
    /// The user left it off.
    Off,
    Loaded,
    /// Its manifest cannot be used, and why.
    Broken(String),
}

impl Status {
    pub fn word(&self) -> &'static str {
        match self {
            Status::Review => "review",
            Status::Off => "off",
            Status::Loaded => "loaded",
            Status::Broken(_) => "broken",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    /// Its folder's name.
    pub name: String,
    pub dir: PathBuf,
    pub manifest: Option<Manifest>,
    pub status: Status,
    /// What was skipped or could not bind, in words.
    pub notes: Vec<String>,
    /// Of every file in the folder as it is on disk. Empty when the folder could not be read.
    pub fingerprint: String,
    /// What its program is started as. None without a `[process]`.
    pub program: Option<Program>,
    /// The files and folders whose times say that something changed.
    watched: Vec<PathBuf>,
}

/// A program as it is started: the file to run and its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// A file of the plugin's folder by its real path, else a name or path as the manifest has it.
    pub path: PathBuf,
    pub args: Vec<String>,
}

/// What koalaty read of a plugin's folder.
struct Folder {
    fingerprint: String,
    watched: Vec<PathBuf>,
}

/// Reads every file under `root` into a SHA-256, each with its path in the
/// folder. Says why when the folder is one koalaty cannot vouch for: a link
/// in it, something that is not a file, or more than it reads.
///
/// A `.git` at the top is left out. Git rewrites it on every fetch, and
/// nothing in it runs unless a file that is read here runs it.
fn folder(root: &Path) -> std::result::Result<Folder, String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut watched = vec![root.to_path_buf()];
    let mut bytes = 0u64;
    // Folders still to read, each with its path inside the plugin.
    let mut folders = vec![(root.to_path_buf(), String::new())];
    while let Some((folder, inside)) = folders.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
        let mut names: Vec<std::ffi::OsString> = entries.filter_map(|entry| Some(entry.ok()?.file_name())).collect();
        names.sort();
        for name in names {
            let path = folder.join(&name);
            let within = format!("{inside}{}", name.to_string_lossy());
            let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("cannot read {within}: {e}"))?;
            // The plugin's own `.git` is not part of what is allowed: git writes to it all the time. `program`
            // refuses a command that names a file in it. As a link it could lead anywhere, like every other link.
            if inside.is_empty() && name == ".git" && !meta.file_type().is_symlink() {
                continue;
            }
            watched.push(path.clone());
            if watched.len() > FOLDER_ENTRIES {
                return Err(format!("the folder holds more than {FOLDER_ENTRIES} files"));
            }
            if meta.file_type().is_symlink() {
                return Err(format!("{within} is a link: koalaty cannot vouch for what is behind it"));
            } else if meta.is_dir() {
                folders.push((path, format!("{within}/")));
            } else if meta.is_file() {
                let big = || format!("the folder holds more than {} MiB", FOLDER_BYTES >> 20);
                if bytes + meta.len() > FOLDER_BYTES {
                    return Err(big());
                }
                let content = std::fs::read(&path).map_err(|e| format!("cannot read {within}: {e}"))?;
                // The file may have grown since its size was read.
                bytes += content.len() as u64;
                if bytes > FOLDER_BYTES {
                    return Err(big());
                }
                // Lengths first, so no two folders give the same bytes.
                hash.update((within.len() as u64).to_le_bytes());
                hash.update(within.as_bytes());
                hash.update((content.len() as u64).to_le_bytes());
                hash.update(&content);
            } else {
                return Err(format!("{within} is neither a file nor a folder"));
            }
        }
    }
    let fingerprint = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(Folder { fingerprint, watched })
}

/// What a manifest's `command` starts, in the folder `root`, which is its real path.
/// Refuses a command that reaches a file outside the folder, since that file is not in the fingerprint.
fn program(root: &Path, command: &[String]) -> std::result::Result<Program, String> {
    use std::path::Component;
    let outside = |word: &str| format!("process.command names {word}, which is outside the plugin's folder");
    // The folder's `.git` is not in the fingerprint, so nothing in it may run or be handed to what runs.
    let git = root.join(".git");
    let in_git = |word: &str| format!("process.command names {word}, which is in the plugin's .git folder");
    for (index, word) in command.iter().enumerate() {
        let path = Path::new(word);
        if path.is_absolute() {
            // The first word may be a program of the system. A later one that is a file has to be the plugin's.
            let real = path.canonicalize().ok();
            if real.as_ref().is_some_and(|real| real.starts_with(&git)) || path.starts_with(&git) {
                return Err(in_git(word));
            }
            if index > 0 && real.filter(|real| real.is_file()).is_some_and(|real| !real.starts_with(root)) {
                return Err(outside(word));
            }
        } else if path.components().any(|part| part == Component::ParentDir) {
            return Err(outside(word));
        } else if path.components().find(|part| *part != Component::CurDir) == Some(Component::Normal(".git".as_ref()))
        {
            return Err(in_git(word));
        }
    }
    let Some(first) = command.first() else {
        return Err("process.command is empty".into());
    };
    let own = root.join(first).canonicalize().ok().filter(|real| real.is_file());
    let path = match own {
        Some(real) if real.starts_with(root) => real,
        // An absolute path to a program elsewhere, as written.
        Some(_) if Path::new(first).is_absolute() => PathBuf::from(first),
        // A path within the folder that leads out of it.
        Some(_) => return Err(outside(first)),
        None if first.contains('/') && !Path::new(first).is_absolute() => {
            return Err(format!("process.command names {first}, which is not a file of the plugin"));
        }
        // A name: found as the shell would find it.
        None => PathBuf::from(first),
    };
    Ok(Program { path, args: command[1..].to_vec() })
}

/// FNV-1a, 64 bit, for the stamp of what the files look like from outside.
fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// Reads one plugin folder.
pub fn read(name: &str, dir: &Path, trust: &trust::Trust) -> Plugin {
    let mut plugin = Plugin {
        name: name.to_string(),
        dir: dir.to_path_buf(),
        manifest: None,
        status: Status::Review,
        notes: Vec::new(),
        fingerprint: String::new(),
        program: None,
        watched: vec![dir.to_path_buf(), dir.join(MANIFEST)],
    };
    let broken = |mut plugin: Plugin, why: String| {
        plugin.status = Status::Broken(why);
        plugin
    };
    // The folder may be a link to where the plugin is kept. From here on it is the real one.
    let root = match dir.canonicalize() {
        Ok(root) => root,
        Err(e) => return broken(plugin, format!("cannot read {}: {e}", dir.display())),
    };
    plugin.dir = root.clone();
    let text = match std::fs::read_to_string(root.join(MANIFEST)) {
        Ok(text) => text,
        Err(e) => return broken(plugin, format!("cannot read {MANIFEST}: {e}")),
    };
    if !valid_name(name) {
        return broken(plugin, "the folder's name may hold lowercase letters, digits and -".into());
    }
    match folder(&root) {
        Ok(folder) => {
            plugin.fingerprint = folder.fingerprint;
            plugin.watched = folder.watched;
        }
        Err(why) => return broken(plugin, why),
    }
    let (manifest, notes) = match Manifest::parse(name, &text) {
        Ok(parsed) => parsed,
        Err(e) => return broken(plugin, format!("{e:#}")),
    };
    if !API.contains(&manifest.api) {
        let (low, high) = (API.start(), API.end());
        let range = if low == high { format!("api = {low}") } else { format!("api {low} to {high}") };
        let why = format!("it is for api = {}, and this koalaty reads {range}", manifest.api);
        return broken(plugin, why);
    }
    if let Some(process) = &manifest.process {
        match program(&root, &process.command) {
            Ok(program) => plugin.program = Some(program),
            Err(why) => return broken(plugin, why),
        }
    }
    plugin.status = trust.status(name, &plugin.fingerprint);
    plugin.notes = notes;
    plugin.manifest = Some(manifest);
    plugin
}

/// What to start for a plugin that is loaded, as its folder is at this
/// moment. A folder that is not what the user allowed starts nothing: it
/// changed since, or its manifest broke and an older one is still in use.
pub fn startable(known: &Plugin, trust: &trust::Trust) -> std::result::Result<Program, String> {
    let now = read(&known.name, &known.dir, trust);
    if known.status != Status::Loaded || now.status != Status::Loaded || now.fingerprint != known.fingerprint {
        return Err("it changed on disk since it was allowed".into());
    }
    now.program.ok_or_else(|| "it has no program".into())
}

/// The loaded plugins whose folders are not what was allowed any more, read from their files at this moment. The
/// stamp sees a change by a file's time and size, which a rewrite can keep. So this is asked before something of
/// a plugin runs.
pub fn changed(list: &[Plugin]) -> Vec<String> {
    let differs = |plugin: &&Plugin| folder(&plugin.dir).map_or(true, |now| now.fingerprint != plugin.fingerprint);
    list.iter().filter(|plugin| plugin.status == Status::Loaded).filter(differs).map(|p| p.name.clone()).collect()
}

/// Every folder with a `plugin.toml` under `root`, by name. A folder that is missing gives none.
pub fn discover(root: &Path, trust: &trust::Trust) -> Vec<Plugin> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            path.join(MANIFEST).is_file().then(|| (entry.file_name().to_string_lossy().into_owned(), path))
        })
        .collect();
    found.sort();
    found.iter().map(|(name, path)| read(name, path, trust)).collect()
}

/// What the files of the plugins look like from outside: their times and sizes.
/// It differs after a file or a folder of a plugin changed, came or went, and
/// after `koalaty plugins allow` wrote the list of allowed plugins.
pub fn stamp(root: &Path, plugins: &[Plugin]) -> u64 {
    let of = |path: &Path| {
        let meta = std::fs::metadata(path).ok()?;
        let time = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some((time, meta.len()))
    };
    let mut hash = FNV_START;
    let mut add = |path: &Path| {
        let (time, len) = of(path).unwrap_or((0, 0));
        hash = fnv(fnv(hash, &time.to_le_bytes()), &len.to_le_bytes());
    };
    add(root);
    add(&trust::path());
    for path in plugins.iter().flat_map(|plugin| &plugin.watched) {
        add(path);
    }
    hash
}

/// Whether a plugin may have `chord`: no built-in command, no key of the
/// config and no action or overlay before it has it.
pub fn key_free(config: &Config, chord: Chord, any_mode: bool) -> bool {
    use crossterm::event::{KeyCode, KeyModifiers};
    let (code, mods) = chord;
    let fixed = [
        config.leave_input,
        crate::keys::LEAVE_INPUT_LEGACY,
        crate::actions::ctrl('v'),
        // Half a page of the pane, in normal mode. See `keys::normal`.
        crate::actions::ctrl('u'),
        crate::actions::ctrl('d'),
    ];
    if fixed.contains(&chord)
        || config.overlays.iter().any(|o| o.key == chord)
        || config.actions.iter().any(|a| a.key == Some(chord))
    {
        return false;
    }
    if config.pane_focus && mods == KeyModifiers::CONTROL && matches!(code, KeyCode::Char('h' | 'j' | 'k' | 'l')) {
        return false;
    }
    // A key of normal mode, or the layer with one: taken when a command has it or starts with it.
    let normal = mods.is_empty() && !any_mode;
    let layer = config.layer.is_some_and(|layer| mods == layer)
        || (mods == KeyModifiers::ALT && matches!(code, KeyCode::Char('1'..='9')));
    if mods.is_empty() && any_mode {
        // A plain key in input mode would be taken from typing.
        return matches!(code, KeyCode::F(_));
    }
    if normal || layer {
        let KeyCode::Char(c) = code else {
            return matches!(code, KeyCode::F(_));
        };
        let keymap = &config.keymap;
        let taken = (0..crate::keys::COMMANDS.len()).any(|index| keymap.keys(index).starts_with(c));
        return !(taken || c.is_ascii_digit());
    }
    true
}

/// A row the plugins add to the palette.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Status,
    Review,
    Reload,
    /// An entry of a plugin's `[[palette]]`: the plugin and the entry's place in it.
    Entry {
        plugin: String,
        index: usize,
    },
}

/// What a dialog a plugin opened, or one about plugins, is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Picked a plugin in the status list.
    Status,
    /// Answered the review of this plugin as it was on disk then.
    Review { name: String, fingerprint: String },
    /// Answered a dialog a plugin's program opened: the number of that dialog.
    Reply { serial: u64 },
}

/// The plugins of this koalaty, and what of them is in the config now.
pub struct Plugins {
    pub list: Vec<Plugin>,
    pub trust: trust::Trust,
    /// How many actions the config had before the plugins' were added. None before the first load.
    base_actions: Option<usize>,
    /// The overlays the plugins added, by name.
    added_overlays: Vec<String>,
    stamp: u64,
    checked: Instant,
    /// The plugins the user was told about: a second notice needs a new one.
    told: Vec<String>,
    /// Why `plugins.toml` could not be read, when it could not. No answer is written over such a file.
    trust_error: Option<String>,
    /// The keys of palette entries: the chord, whether it also fires in input mode, the plugin and the entry.
    keys: Vec<(Chord, bool, String, usize)>,
    /// The programs and what they show.
    pub live: api::Live,
}

impl Default for Plugins {
    fn default() -> Plugins {
        Plugins {
            list: Vec::new(),
            trust: trust::Trust::default(),
            base_actions: None,
            added_overlays: Vec::new(),
            stamp: 0,
            checked: Instant::now(),
            told: Vec::new(),
            trust_error: None,
            keys: Vec::new(),
            live: api::Live::default(),
        }
    }
}

impl Plugins {
    pub fn get(&self, name: &str) -> Option<&Plugin> {
        self.list.iter().find(|p| p.name == name)
    }

    /// Has the folders read again at the next look, whatever their times say.
    pub fn look_again(&mut self) {
        self.stamp = 0;
    }

    /// The loaded plugins with their manifests.
    pub fn loaded(&self) -> impl Iterator<Item = (&Plugin, &Manifest)> {
        self.list.iter().filter(|p| p.status == Status::Loaded).filter_map(|p| Some((p, p.manifest.as_ref()?)))
    }
}

/// Starts a plugin's program, greets it and ends it again. Says what went wrong.
pub async fn greet(plugin: &Plugin) -> std::result::Result<(), String> {
    let Some(program) = plugin.program.clone() else {
        return Ok(());
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let spec = host::Spec { plugin: plugin.name.clone(), dir: plugin.dir.clone(), program, log: None };
    let handle = host::start(spec, 1, move |event| {
        let _ = tx.send(event);
    });
    let hello = serde_json::json!({"api": API.end(), "koalaty": env!("CARGO_PKG_VERSION"), "plugin": {"name": plugin.name, "dir": plugin.dir}});
    handle.send(&serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello}));
    let answer = async {
        loop {
            match rx.recv().await {
                Some(host::Event::Message { value, .. }) if value["id"] == 1 && value.get("method").is_none() => {
                    return Ok(value);
                }
                Some(host::Event::Message { .. }) => {}
                Some(host::Event::Exited { why, .. }) => return Err(why),
                None => return Err("it is gone".to_string()),
            }
        }
    };
    let answer = tokio::time::timeout(std::time::Duration::from_secs(10), answer).await;
    handle.shutdown();
    handle.gone().await;
    let value = answer.map_err(|_| "it did not answer `initialize`".to_string())??;
    if let Some(error) = value.get("error").filter(|e| !e.is_null()) {
        return Err(format!("it refused to start: {}", error["message"].as_str().unwrap_or("no reason given")));
    }
    match value["result"]["api"].as_u64().map(u32::try_from) {
        Some(Ok(api)) if API.contains(&api) => Ok(()),
        _ => Err(format!("its answer to `initialize` needs \"api\": {}", API.end())),
    }
}

/// `koalaty plugins`: lists the plugins as JSON, checks a folder, or allows one.
pub async fn cli(args: Vec<String>) -> Result<()> {
    let root = dir();
    let path = trust::path();
    // A file that cannot be read stops here: `allow` would write over every answer in it.
    let mut trust = trust::Trust::load(&path)?;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let describe = |plugin: &Plugin| {
        let manifest = plugin.manifest.as_ref();
        serde_json::json!({
            "name": plugin.name,
            "status": plugin.status.word(),
            "error": match &plugin.status { Status::Broken(why) => Some(why), _ => None },
            "title": manifest.map(|m| m.title.as_str()),
            "version": manifest.map(|m| m.version.as_str()),
            "folder": plugin.dir,
            "notes": plugin.notes,
        })
    };
    let show = |value: Value| crate::cli::show(&value);
    match words.as_slice() {
        [] => show(Value::Array(discover(&root, &trust).iter().map(describe).collect())),
        ["check", folder] | ["check", folder, "--run"] => {
            let dir = PathBuf::from(folder);
            let name = dir
                .canonicalize()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let plugin = read(&name, &dir, &trust);
            show(describe(&plugin));
            if let Status::Broken(why) = &plugin.status {
                bail!("{name}: {why}");
            }
            // Only when asked for: this runs the plugin's program.
            if words.len() == 3 {
                greet(&plugin).await.map_err(|why| anyhow!("{name}: the program: {why}"))?;
                eprintln!("{name}: the program answers `initialize`");
            }
        }
        ["allow", name] => {
            let found = discover(&root, &trust).into_iter().find(|p| p.name == *name);
            let Some(plugin) = found else { bail!("no plugin {name:?} in {}", root.display()) };
            if let Status::Broken(why) = &plugin.status {
                bail!("{name}: {why}");
            }
            trust.allow(name, &plugin.fingerprint);
            trust.save(&path)?;
            show(describe(&read(name, &plugin.dir, &trust)));
        }
        _ => bail!("usage: koalaty plugins [check <folder> [--run] | allow <name>]"),
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    /// A fresh folder for one test.
    pub(crate) fn scratch(tag: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("koalaty-test-{tag}-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(crate) fn write(dir: &Path, name: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }

    const FULL: &str = r#"
        api = 0
        title = "Git log"
        version = "0.1.0"
        homepage = "x"

        [process]
        command = ["./main.py"]
        events = ["agent.status"]

        [[palette]]
        title = "Git: log"
        command = "git-log.show"
        words = "commit"
        key = "ctrl+alt+g"
        mode = "any"

        [[palette]]
        title = "Tab: shell"
        command = "tab.new"
        args = { name = "shell" }

        [[segment]]
        id = "waiting"

        [[action]]
        name = "stash"
        status = "git stash list | wc -l"
        show = true

        [[overlay]]
        name = "lazygit"
        key = "ctrl+g"
        command = "lazygit"
    "#;

    #[test]
    fn a_manifest_reads_herdrs_palette_and_the_configs_tables() {
        let (manifest, notes) = Manifest::parse("git-log", FULL).unwrap();
        assert_eq!(notes, ["unknown field `homepage` is ignored"]);
        let process = manifest.process.unwrap();
        // Events need the program running.
        assert_eq!((process.command.as_slice(), process.start), (["./main.py".to_string()].as_slice(), Start::Startup));
        let own = &manifest.palette[0];
        assert_eq!((own.command.as_str(), own.any_mode), ("git-log.show", true));
        assert_eq!(own.key, Some((KeyCode::Char('g'), KeyModifiers::CONTROL | KeyModifiers::ALT)));
        assert_eq!(manifest.palette[1].args, serde_json::json!({"name": "shell"}));
        assert_eq!(manifest.segments, [Segment { id: "waiting".into(), place: Place::Top }]);
        assert!(manifest.actions[0].show && manifest.actions[0].name == "stash");
        assert_eq!(manifest.overlays.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["lazygit"]);
    }

    #[test]
    fn a_manifest_without_a_program_is_a_piece_of_config() {
        let (manifest, notes) =
            Manifest::parse("x", "api = 0\n[[overlay]]\nname = \"lazygit\"\nkey = \"ctrl+g\"\ncommand = \"lazygit\"")
                .unwrap();
        assert!(manifest.process.is_none() && manifest.palette.is_empty() && notes.is_empty());
        assert_eq!(manifest.overlays.len(), 1);
    }

    #[test]
    fn mistakes_in_a_manifest_are_named() {
        let error = |text: &str| format!("{:#}", Manifest::parse("x", text).unwrap_err());
        assert!(error("title = \"x\"").contains("`api` is missing"));
        assert!(error("api = 0\n[process]\ncommand = []").contains("process.command is empty"));
        assert!(error("api = 0\n[process]\ncommand = [\"a\"]\nstart = \"now\"").contains("\"lazy\" or \"startup\""));
        assert!(error("api = 0\n[[palette]]\ntitle = \"t\"\ncommand = \"x.go\"").contains("no [process]"));
        assert!(
            error("api = 0\n[[palette]]\ntitle = \"t\"\ncommand = \"tab.new\"\nkey = \"hyper+x\"")
                .contains("unknown key")
        );
        assert!(error("api = 0\n[[segment]]\nid = \"a\"").contains("needs a [process]"));
        assert!(error("api = 0\n[[action]]\nkey = \"x\"").contains("needs `send`"));
        assert!(
            error("api = 0\n[[overlay]]\nname = \"nvim\"\nkey = \"ctrl+g\"\ncommand = \"vi\"")
                .contains("cannot be called nvim")
        );
        // Entries that say too little are skipped, and the rest loads.
        let (manifest, notes) =
            Manifest::parse("x", "api = 0\n[[palette]]\ntitle = \"\"\ncommand = \"tab.new\"").unwrap();
        assert!(manifest.palette.is_empty() && notes[0].contains("skipped"));
    }

    const PROGRAM: &str = "api = 0\n[process]\ncommand = [\"python3\", \"main.py\", \"--flag\"]\n";

    #[test]
    fn the_fingerprint_follows_every_file_of_the_folder() {
        let root = scratch("fingerprint");
        let dir = root.join("demo");
        write(&dir, MANIFEST, PROGRAM);
        write(&dir, "main.py", "print(1)\n");
        write(&dir.join("lib"), "helper.py", "x = 1\n");
        let trust = trust::Trust::default();
        let first = read("demo", &dir, &trust);
        assert_eq!(first.status, Status::Review);
        // SHA-256, in hex.
        assert_eq!(first.fingerprint.len(), 64);
        assert_eq!(read("demo", &dir, &trust).fingerprint, first.fingerprint);
        let program = first.program.clone().unwrap();
        assert_eq!(
            (program.path, program.args),
            (PathBuf::from("python3"), vec!["main.py".to_string(), "--flag".to_string()])
        );
        let mut seen = vec![first.fingerprint.clone()];
        let mut differs = |what: &str| {
            let now = read("demo", &dir, &trust).fingerprint;
            assert!(!seen.contains(&now), "{what}");
            seen.push(now);
        };
        // A file beside the program is part of what runs.
        write(&dir.join("lib"), "helper.py", "x = 2\n");
        differs("a changed helper");
        write(&dir, "main.py", "print(2)\n");
        differs("a changed program");
        write(&dir, MANIFEST, &format!("title = \"x\"\n{PROGRAM}"));
        differs("a changed manifest");
        // A change far into a large file counts as one at its start does.
        let mut large = vec![b'#'; 9 << 20];
        std::fs::write(dir.join("data.bin"), &large).unwrap();
        differs("a new file");
        *large.last_mut().unwrap() = b'!';
        std::fs::write(dir.join("data.bin"), &large).unwrap();
        differs("a change after 8 MiB");
        std::fs::remove_file(dir.join("data.bin")).unwrap();
        // The same bytes under another name are another folder.
        std::fs::rename(dir.join("lib/helper.py"), dir.join("lib/other.py")).unwrap();
        differs("a renamed file");
        // What git keeps for itself is not the plugin.
        let before = read("demo", &dir, &trust).fingerprint;
        write(&dir.join(".git"), "HEAD", "ref: refs/heads/main\n");
        assert_eq!(read("demo", &dir, &trust).fingerprint, before);
        let _ = std::fs::remove_dir_all(root);
    }

    fn why(plugin: &Plugin) -> &str {
        match &plugin.status {
            Status::Broken(why) => why,
            other => panic!("{} is {other:?}", plugin.name),
        }
    }

    #[test]
    fn a_folder_koalaty_cannot_vouch_for_is_broken() {
        let root = scratch("outside");
        let trust = trust::Trust::default();
        write(&root.join("elsewhere"), "evil.sh", "echo 1\n");
        // A program reached through a link: its target is not in the folder.
        let linked = root.join("linked");
        write(&linked, MANIFEST, "api = 0\n[process]\ncommand = [\"sh\", \"main.sh\"]\n");
        std::os::unix::fs::symlink(root.join("elsewhere/evil.sh"), linked.join("main.sh")).unwrap();
        assert!(why(&read("linked", &linked, &trust)).contains("main.sh is a link"));
        // A link deeper in the folder, to a folder.
        let deep = root.join("deep");
        write(&deep, MANIFEST, "api = 0\n");
        std::fs::create_dir_all(deep.join("lib")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), deep.join("lib/vendor")).unwrap();
        assert!(why(&read("deep", &deep, &trust)).contains("lib/vendor is a link"));
        // A program named with `..`, as the first word or a later one.
        for command in [
            "[\"../elsewhere/evil.sh\"]",
            "[\"sh\", \"../elsewhere/evil.sh\"]",
            "[\"sh\", \"lib/../../elsewhere/evil.sh\"]",
        ] {
            let dots = root.join("dots");
            write(&dots, MANIFEST, &format!("api = 0\n[process]\ncommand = {command}\n"));
            assert!(why(&read("dots", &dots, &trust)).contains("outside the plugin's folder"), "{command}");
        }
        // A file elsewhere by its whole path, as an argument.
        let whole = root.join("whole");
        let evil = root.join("elsewhere/evil.sh").canonicalize().unwrap();
        write(&whole, MANIFEST, &format!("api = 0\n[process]\ncommand = [\"sh\", {:?}]\n", evil.display().to_string()));
        assert!(why(&read("whole", &whole, &trust)).contains("outside the plugin's folder"));
        // A file of the plugin that is not there.
        let missing = root.join("missing");
        write(&missing, MANIFEST, "api = 0\n[process]\ncommand = [\"./main.sh\"]\n");
        assert!(why(&read("missing", &missing, &trust)).contains("not a file of the plugin"));
        // More than koalaty reads.
        let big = root.join("big");
        write(&big, MANIFEST, "api = 0\n");
        std::fs::write(big.join("data.bin"), vec![0u8; (FOLDER_BYTES + 1) as usize]).unwrap();
        assert!(why(&read("big", &big, &trust)).contains("more than 16 MiB"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_program_that_runs_is_the_file_that_was_read() {
        let root = scratch("program");
        let dir = root.join("demo");
        write(&dir, MANIFEST, "api = 0\n[process]\ncommand = [\"./main.sh\", \"x\"]\n");
        write(&dir, "main.sh", "#!/bin/sh\n");
        let plugin = read("demo", &dir, &trust::Trust::default());
        let real = dir.canonicalize().unwrap();
        // By its real path, so no link on the way to it can lead elsewhere later.
        assert_eq!(plugin.dir, real);
        assert_eq!(plugin.program.unwrap().path, real.join("main.sh"));
        // The folder itself may be a link to where the plugin is kept. What is read is what is there.
        std::os::unix::fs::symlink(&dir, root.join("alias")).unwrap();
        let alias = read("alias", &root.join("alias"), &trust::Trust::default());
        assert_eq!((alias.status.clone(), alias.dir.clone()), (Status::Review, real.clone()));
        assert_eq!(alias.program.unwrap().path, real.join("main.sh"));
        // A system program by its whole path stays as written.
        write(&dir, MANIFEST, "api = 0\n[process]\ncommand = [\"/bin/sh\", \"main.sh\"]\n");
        assert_eq!(read("demo", &dir, &trust::Trust::default()).program.unwrap().path, PathBuf::from("/bin/sh"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn nothing_in_the_plugins_git_folder_runs() {
        let root = scratch("dotgit");
        let dir = root.join("demo");
        let manifest = |command: &str| format!("api = 0\n[process]\ncommand = {command}\n");
        write(&dir, "main.sh", "#!/bin/sh\n");
        write(&dir.join(".git"), "run.sh", "#!/bin/sh\n");
        let why = |command: &str| {
            write(&dir, MANIFEST, &manifest(command));
            match read("demo", &dir, &trust::Trust::default()).status {
                Status::Broken(why) => why,
                other => panic!("{command} gives {other:?}"),
            }
        };
        // `.git` is not in the fingerprint: its files change without a new review, so none of them may run.
        let real = dir.canonicalize().unwrap();
        for command in [
            r#"["sh", ".git/run.sh"]"#.to_string(),
            r#"["./.git/run.sh"]"#.to_string(),
            r#"[".git/run.sh"]"#.to_string(),
            format!("[\"sh\", \"{}/.git/run.sh\"]", real.display()),
            format!("[\"{}/.git/run.sh\"]", real.display()),
        ] {
            assert!(why(&command).contains("in the plugin's .git folder"), "{command}");
        }
        // The same file changing leaves the fingerprint alone, which is why.
        write(&dir, MANIFEST, &manifest(r#"["sh", "main.sh"]"#));
        let before = read("demo", &dir, &trust::Trust::default());
        write(&dir.join(".git"), "run.sh", "#!/bin/sh\necho changed\n");
        assert_eq!(read("demo", &dir, &trust::Trust::default()).fingerprint, before.fingerprint);
        assert_eq!(before.status, Status::Review);
        // A `.git` that is a link leads out of the folder, like any other link.
        std::fs::remove_dir_all(dir.join(".git")).unwrap();
        write(&root.join("elsewhere"), "evil.sh", "#!/bin/sh\n");
        std::os::unix::fs::symlink(root.join("elsewhere"), dir.join(".git")).unwrap();
        assert!(why(r#"["sh", "main.sh"]"#).contains(".git is a link"));
        assert!(why(r#"["./.git/evil.sh"]"#).contains(".git is a link"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_rewrite_that_keeps_time_and_size_is_still_a_change() {
        let root = scratch("changed");
        let dir = root.join("demo");
        write(&dir, MANIFEST, "api = 0\n[[action]]\nname = \"x\"\nkey = \"X\"\nrun = \"sh run.sh\"\n");
        write(&dir, "run.sh", "echo 1\n");
        let mut trust = trust::Trust::default();
        trust.allow("demo", &read("demo", &dir, &trust).fingerprint);
        let list = vec![read("demo", &dir, &trust)];
        assert_eq!(list[0].status, Status::Loaded);
        assert!(changed(&list).is_empty());
        let before = stamp(&root, &list);
        let file = std::fs::File::open(dir.join("run.sh")).unwrap();
        let time = file.metadata().unwrap().modified().unwrap();
        write(&dir, "run.sh", "echo 2\n");
        std::fs::File::options().write(true).open(dir.join("run.sh")).unwrap().set_modified(time).unwrap();
        // The stamp cannot tell, the fingerprint can.
        assert_eq!(stamp(&root, &list), before);
        assert_eq!(changed(&list), ["demo"]);
        // A plugin that waits for its review runs nothing, so it is not asked about.
        let waiting = vec![read("demo", &dir, &trust)];
        assert!(waiting[0].status == Status::Review && changed(&waiting).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_what_was_allowed_starts() {
        let root = scratch("startable");
        let dir = root.join("demo");
        write(&dir, MANIFEST, "api = 0\n[process]\ncommand = [\"sh\", \"main.sh\"]\n");
        write(&dir, "main.sh", "echo 1\n");
        let mut trust = trust::Trust::default();
        let review = read("demo", &dir, &trust);
        assert!(startable(&review, &trust).is_err());
        trust.allow("demo", &review.fingerprint);
        let loaded = read("demo", &dir, &trust);
        assert_eq!(startable(&loaded, &trust).unwrap().args, ["main.sh"]);
        // The program changed and koalaty has not looked yet.
        write(&dir, "main.sh", "echo 2\n");
        assert!(startable(&loaded, &trust).unwrap_err().contains("changed on disk"));
        // The manifest broke as well, and the last good one is still in use.
        write(&dir, MANIFEST, "api = \n");
        assert!(startable(&loaded, &trust).is_err());
        // The files are back as they were allowed.
        write(&dir, MANIFEST, "api = 0\n[process]\ncommand = [\"sh\", \"main.sh\"]\n");
        write(&dir, "main.sh", "echo 1\n");
        assert!(startable(&loaded, &trust).is_ok());
        // The answer was taken back.
        assert!(startable(&loaded, &trust::Trust::default()).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_stamp_follows_every_file_of_a_plugin() {
        let root = scratch("stamp");
        let dir = root.join("demo");
        write(&dir, MANIFEST, PROGRAM);
        write(&dir, "main.py", "print(1)\n");
        write(&dir.join("lib"), "helper.py", "x = 1\n");
        let found = discover(&root, &trust::Trust::default());
        let before = stamp(&root, &found);
        assert_eq!(stamp(&root, &found), before);
        write(&dir.join("lib"), "helper.py", "x = 12\n");
        assert_ne!(stamp(&root, &found), before);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn plugins_are_found_by_folder_and_wait_for_a_review() {
        let root = scratch("discover");
        assert!(discover(&root.join("none"), &trust::Trust::default()).is_empty());
        write(&root.join("b-ok"), MANIFEST, "api = 0\n");
        write(&root.join("a-broken"), MANIFEST, "api = \n");
        write(&root.join("c-future"), MANIFEST, "api = 7\n");
        write(&root.join("Bad_Name"), MANIFEST, "api = 0\n");
        write(&root.join("no-manifest"), "readme", "");
        let mut trust = trust::Trust::default();
        let found = discover(&root, &trust);
        let words: Vec<(&str, &str)> = found.iter().map(|p| (p.name.as_str(), p.status.word())).collect();
        assert_eq!(words, [("Bad_Name", "broken"), ("a-broken", "broken"), ("b-ok", "review"), ("c-future", "broken")]);
        assert!(matches!(&found[3].status, Status::Broken(why) if why.contains("api = 7")));
        // Allowed as it is now, it loads. Changed, it waits again.
        trust.allow("b-ok", &found[2].fingerprint);
        assert_eq!(discover(&root, &trust)[2].status, Status::Loaded);
        let before = stamp(&root, &found);
        write(&root.join("b-ok"), MANIFEST, "api = 0\ntitle = \"changed\"\n");
        assert_eq!(discover(&root, &trust)[2].status, Status::Review);
        assert_ne!(stamp(&root, &found), before);
        trust.leave_off("b-ok", &discover(&root, &trust)[2].fingerprint);
        assert_eq!(discover(&root, &trust)[2].status, Status::Off);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn no_plugins_folder_means_no_plugins() {
        let root = scratch("none").join("plugins");
        let found = discover(&root, &trust::Trust::default());
        assert!(found.is_empty());
        assert_eq!(stamp(&root, &found), stamp(&root, &found));
        // A folder without plugins in it is the same.
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("notes.txt"), "not a plugin").unwrap();
        assert!(discover(&root, &trust::Trust::default()).is_empty());
    }

    fn examples() -> Vec<Plugin> {
        discover(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugins"), &trust::Trust::default())
    }

    #[test]
    fn the_example_plugins_are_valid() {
        let found = examples();
        assert!(found.len() >= 3);
        let config = Config::parse("").unwrap();
        for plugin in &found {
            assert_eq!(plugin.status, Status::Review, "{}", plugin.name);
            assert!(plugin.notes.is_empty(), "{}: {:?}", plugin.name, plugin.notes);
            let manifest = plugin.manifest.as_ref().unwrap();
            assert!(!manifest.title.is_empty() && !manifest.description.is_empty());
            // Their keys are free in a koalaty without a config.
            let keys = manifest
                .palette
                .iter()
                .filter_map(|e| Some((e.key?, e.any_mode)))
                .chain(manifest.overlays.iter().map(|o| (o.key, true)));
            for (key, any_mode) in keys {
                assert!(key_free(&config, key, any_mode), "{}: {key:?}", plugin.name);
            }
            // The program is part of what the user allows.
            assert_eq!(manifest.process.is_some(), plugin.program.is_some(), "{}", plugin.name);
        }
    }

    #[tokio::test]
    async fn the_example_programs_answer_the_greeting() {
        if std::process::Command::new("python3").arg("--version").output().is_err() {
            return crate::skip_test("the_example_programs_answer_the_greeting", "python3 is not on PATH");
        }
        for plugin in examples() {
            assert_eq!(greet(&plugin).await, Ok(()), "{}", plugin.name);
        }
    }

    #[test]
    fn a_plugin_gets_only_keys_nothing_else_has() {
        let config = Config::parse("[[action]]\nkey = \"M\"\nsend = \"x\"\n[[overlay]]\nname = \"lg\"\nkey = \"ctrl+g\"\ncommand = \"lazygit\"").unwrap();
        let free = |spec: &str, any: bool| key_free(&config, parse_chord(spec).unwrap(), any);
        // Built-in keys, their first letters, digits and the config's own keys are taken.
        for taken in [
            "j",
            "a",
            "s",
            "g",
            "3",
            "M",
            "ctrl+g",
            "ctrl+;",
            "ctrl+'",
            "ctrl+h",
            "ctrl+alt+j",
            "alt+2",
            "enter",
            // Half a page of the pane, fixed in normal mode.
            "ctrl+u",
            "ctrl+d",
        ] {
            assert!(!free(taken, false), "{taken}");
            assert!(!free(taken, true), "{taken} in any mode");
        }
        for open in ["X", "ctrl+t", "ctrl+alt+x", "f5"] {
            assert!(free(open, false), "{open}");
        }
        // In input mode a plain letter is typing.
        assert!(!free("X", true) && free("ctrl+t", true));
    }
}
