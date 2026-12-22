//! Puts the audio effect on a device and removes it, in the Windows registry.
//!
//! Each operation is one transaction: everything is written, or nothing. The original values and
//! the ones put in place are kept in a journal, to give Windows back exactly what it had. The
//! effects of the manufacturer stay: ours comes after them.

use crate::payload::Effect;
use crate::privilege::Restore;
use rustudio_audio::Flow;
use rustudio_link::{is_effect, is_guid};
use std::io;
use windows::Wdk::System::Registry::NtDeleteKey;
use windows::Win32::Foundation::HANDLE;
use winreg::enums::*;
use winreg::transaction::Transaction;
use winreg::types::{FromRegValue, ToRegValue};
use winreg::{RegKey, RegValue};

const DEVICES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio";
const JOURNAL: &str = r"SOFTWARE\Rustudio\Devices";
const COM: &str = r"SOFTWARE\Classes\CLSID";
const EFFECTS: &str = r"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects";

/// Effects of a device: 1 and 2 for old drivers, 5 to 7 since Windows 8.1, and the same ones as
/// lists from 13 to 15 since Windows 10.
const FX: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},";
const MODES: &str = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},";
/// « Disable all enhancements » in the Sound control panel.
const DISABLED: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";

const DEFAULT: &str = "{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}";
const COMMUNICATIONS: &str = "{98951333-B9CD-48B1-A0A3-FF40682D73F7}";
const SPEECH: &str = "{FC1CFC9B-B9D6-4CFA-B5E0-4BB2166878B2}";

/// Microphone effect of Rustudio 6, and its journal.
const OLD_CLASS: &str = "{F032FD61-4408-4491-AD71-E802D82B33A3}";
const OLD_JOURNAL: &str = r"SOFTWARE\Rustudio\Micro\Endpoints";

/// Place of the effect in the Windows audio engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// All the sound of the device, right before or after the hardware. The best choice.
    Endpoint = 7,
    /// The mix of the programs, for outputs without a device effect (Bluetooth).
    Mode = 6,
    /// Each stream, as a last resort.
    Stream = 5,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Endpoint, Self::Mode, Self::Stream];

    fn single(self) -> String {
        format!("{FX}{}", self as u32)
    }

    fn list(self) -> String {
        format!("{FX}{}", self as u32 + 8)
    }

    fn modes(self) -> String {
        format!("{MODES}{}", self as u32)
    }
}

/// Windows folder of a direction.
fn folder(flow: Flow) -> &'static str {
    if flow == Flow::Output { "Render" } else { "Capture" }
}

fn machine() -> RegKey {
    RegKey::predef(HKEY_LOCAL_MACHINE)
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(x) => Ok(Some(x)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn path(flow: Flow, guid: &str) -> io::Result<String> {
    if is_guid(guid) {
        Ok(format!(r"{DEVICES}\{}\{guid}", folder(flow)))
    } else {
        Err(io::ErrorKind::InvalidInput.into())
    }
}

fn write(key: &RegKey, name: &str, value: Option<&RegValue>) -> io::Result<()> {
    match value {
        Some(v) => key.set_raw_value(name, v),
        None => optional(key.delete_value(name)).map(|_| ()),
    }
}

/// Text or list of texts, without its empty items.
fn items(key: &RegKey, name: &str) -> io::Result<Vec<String>> {
    let Some(value) = optional(key.get_raw_value(name))? else { return Ok(Vec::new()) };
    let all =
        Vec::<String>::from_reg_value(&value).or_else(|_| String::from_reg_value(&value).map(|s| vec![s]));
    Ok(all.unwrap_or_default().into_iter().filter(|s| is_guid(s) && !is_empty_guid(s)).collect())
}

fn is_empty_guid(guid: &str) -> bool {
    guid.bytes().all(|b| matches!(b, b'{' | b'}' | b'-' | b'0'))
}

/// Place of the effect on a device, as Windows sees it.
pub fn slot(flow: Flow, guid: &str) -> Option<Slot> {
    let fx = machine().open_subkey(format!(r"{}\FxProperties", path(flow, guid).ok()?)).ok()?;
    Slot::ALL.into_iter().find(|s| {
        // A list replaces the single value.
        let list = items(&fx, &s.list()).unwrap_or_default();
        let active = if list.is_empty() { items(&fx, &s.single()).unwrap_or_default() } else { list };
        active.iter().any(|g| is_effect(g))
    })
}

/// True when Windows ignores every effect of this device.
pub fn disabled(flow: Flow, guid: &str) -> bool {
    path(flow, guid)
        .and_then(|p| machine().open_subkey(format!(r"{p}\FxProperties")))
        .and_then(|fx| fx.get_value::<u32, _>(DISABLED))
        .is_ok_and(|n| n != 0)
}

/// Devices Rustudio has put its effect on, according to its journal.
pub fn managed() -> io::Result<Vec<(Flow, String)>> {
    let Some(root) = optional(machine().open_subkey(JOURNAL))? else { return Ok(Vec::new()) };
    let mut found = Vec::new();
    for guid in root.enum_keys().flatten().filter(|g| is_guid(g)) {
        let flow: String = root.open_subkey(&guid)?.get_value("Flow")?;
        found.push((if flow == folder(Flow::Output) { Flow::Output } else { Flow::Input }, guid));
    }
    Ok(found)
}

/// Version of the effect put on a device, according to the journal.
pub fn class(guid: &str) -> Option<String> {
    is_guid(guid)
        .then(|| machine().open_subkey(format!(r"{JOURNAL}\{guid}")).ok()?.get_value("Class").ok())?
}

/// Writes down that the effect has been seen at work on a device, at its current place.
pub fn confirm(guid: &str) -> io::Result<()> {
    let path = format!(r"{JOURNAL}\{guid}");
    machine().open_subkey_with_flags(path, KEY_SET_VALUE)?.set_value("Confirmed", &1u32)
}

pub fn confirmed(guid: &str) -> bool {
    let entry = machine().open_subkey(format!(r"{JOURNAL}\{guid}"));
    entry.and_then(|key| key.get_value::<u32, _>("Confirmed")).is_ok_and(|n| n == 1)
}

struct Journal {
    before: RegKey,
    after: RegKey,
    names: RegKey,
}

impl Journal {
    fn open(entry: &RegKey, tx: &Transaction) -> io::Result<Self> {
        Ok(Self {
            before: entry.create_subkey_transacted("Before", tx)?.0,
            after: entry.create_subkey_transacted("After", tx)?.0,
            names: entry.create_subkey_transacted("Names", tx)?.0,
        })
    }

    /// Changes a value and keeps the original one, only the first time.
    fn change(&self, fx: &RegKey, name: &str, new: Option<RegValue>) -> io::Result<()> {
        let old = optional(fx.get_raw_value(name))?;
        if old == new {
            return Ok(());
        }
        if optional(self.names.get_raw_value(name))?.is_none() {
            write(&self.before, name, old.as_ref())?;
            self.names.set_value(name, &1u32)?;
        }
        write(&self.after, name, new.as_ref())?;
        write(fx, name, new.as_ref())
    }

    /// Puts the original values back, except those Windows or a driver has changed since. `ours`
    /// tells our effects from the others.
    fn restore(&self, fx: &RegKey, ours: fn(&str) -> bool) -> io::Result<()> {
        let names = self.names.enum_values().flatten().map(|(n, _)| n);
        for name in names.filter(|n| n.starts_with('{')).collect::<Vec<_>>() {
            let current = optional(fx.get_raw_value(&name))?;
            if current == optional(self.after.get_raw_value(&name))? {
                write(fx, &name, optional(self.before.get_raw_value(&name))?.as_ref())?;
            } else if let Some(value) = current {
                // Changed by somebody else: only take our effect out.
                if let Ok(list) = Vec::<String>::from_reg_value(&value)
                    && list.iter().any(|g| ours(g))
                {
                    let rest: Vec<String> = list.into_iter().filter(|g| !ours(g)).collect();
                    let rest = (!rest.is_empty()).then(|| rest.to_reg_value());
                    write(fx, &name, rest.as_ref())?;
                } else if String::from_reg_value(&value).is_ok_and(|g| ours(&g)) {
                    write(fx, &name, None)?;
                }
            }
        }
        Ok(())
    }
}

fn register(tx: &Transaction, effect: &Effect) -> io::Result<()> {
    let class = &effect.class;
    let (com, _) = machine().create_subkey_transacted(format!(r"{COM}\{class}\InprocServer32"), tx)?;
    com.set_value("", &effect.dll.as_os_str())?;
    com.set_value("ThreadingModel", &"Both")?;
    let (apo, _) = machine().create_subkey_transacted(format!(r"{EFFECTS}\{class}"), tx)?;
    apo.set_value("FriendlyName", &"Rustudio")?;
    apo.set_value("Copyright", &"Rustudio (MIT)")?;
    for (name, value) in [
        ("MajorVersion", 1u32),
        ("MinorVersion", 0),
        ("Flags", 15),
        ("MinInputConnections", 1),
        ("MaxInputConnections", 1),
        ("MinOutputConnections", 1),
        ("MaxOutputConnections", 1),
        ("MaxInstances", u32::MAX),
        ("NumAPOInterfaces", 1),
    ] {
        apo.set_value(name, &value)?;
    }
    apo.set_value("APOInterface0", &"{FD7F2B29-24D0-4B5C-B177-592C39F9CA10}")
}

fn unregister(tx: &Transaction, class: &str) -> io::Result<()> {
    for key in
        [format!(r"{COM}\{class}\InprocServer32"), format!(r"{COM}\{class}"), format!(r"{EFFECTS}\{class}")]
    {
        optional(machine().delete_subkey_transacted(key, tx))?;
    }
    Ok(())
}

/// Forgets the versions of the effect no device uses any more, then the journal if it is empty.
fn tidy(tx: &Transaction) -> io::Result<()> {
    let mut used = Vec::new();
    if let Some(root) = optional(machine().open_subkey_transacted(JOURNAL, tx))? {
        for guid in root.enum_keys().flatten() {
            used.push(root.open_subkey_transacted(guid, tx)?.get_value::<String, _>("Class")?);
        }
        drop(root);
        if used.is_empty() {
            machine().delete_subkey_transacted(JOURNAL, tx)?;
        }
    }
    let Some(all) = optional(machine().open_subkey_transacted(EFFECTS, tx))? else { return Ok(()) };
    let old: Vec<String> = all.enum_keys().flatten().filter(|c| is_effect(c) && !used.contains(c)).collect();
    drop(all);
    old.iter().try_for_each(|class| unregister(tx, class))
}

/// Opens the effects of a device, with the owner and the permissions its driver gave them.
fn effects(endpoint: &RegKey, tx: &Transaction) -> io::Result<(RegKey, bool)> {
    let (fx, status) = endpoint.create_subkey_transacted_with_options_flags(
        "FxProperties",
        tx,
        REG_OPTION_BACKUP_RESTORE,
        KEY_ALL_ACCESS,
    )?;
    Ok((fx, status == REG_CREATED_NEW_KEY))
}

/// Puts a version of the effect at a place, instead of the previous one.
pub fn attach(flow: Flow, guid: &str, wanted: Slot, effect: &Effect) -> io::Result<()> {
    let path = path(flow, guid)?;
    let _privilege = Restore::acquire()?;
    let tx = Transaction::new()?;
    remove(flow, guid, &tx)?;
    let endpoint = machine().open_subkey_transacted(&path, &tx)?;
    let (fx, created) = effects(&endpoint, &tx)?;
    let (entry, _) = machine().create_subkey_transacted(format!(r"{JOURNAL}\{guid}"), &tx)?;
    entry.set_value("Flow", &folder(flow))?;
    entry.set_value("Class", &effect.class)?;
    entry.set_value("CreatedFx", &u32::from(created))?;
    let journal = Journal::open(&entry, &tx)?;

    // A driver older than Windows 8.1 only has two effects. A recent one would make Windows ignore
    // them: copy them to the matching places.
    let modern = Slot::ALL.into_iter().any(|s| {
        items(&fx, &s.single()).is_ok_and(|v| !v.is_empty())
            || items(&fx, &s.list()).is_ok_and(|v| !v.is_empty())
    });
    if !modern {
        for (old, new) in [(1, Slot::Stream), (2, Slot::Mode)] {
            if let Some(vendor) = items(&fx, &format!("{FX}{old}"))?.first() {
                journal.change(&fx, &new.single(), Some(vendor.to_reg_value()))?;
                journal.change(&fx, &new.modes(), Some(vec![DEFAULT].to_reg_value()))?;
            }
        }
    }

    let vendors: Vec<String> = [wanted.list(), wanted.single()]
        .iter()
        .map(|name| items(&fx, name))
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
        .into_iter()
        .filter(|g| !is_effect(g))
        .collect();
    if vendors.is_empty() {
        journal.change(&fx, &wanted.single(), Some(effect.class.to_reg_value()))?;
    } else {
        // On an output, come after the effects of the manufacturer. On a microphone too: there, the
        // sound goes from the hardware to the programs.
        let mut all = vendors;
        all.push(effect.class.clone());
        journal.change(&fx, &wanted.list(), Some(all.to_reg_value()))?;
    }
    if items(&fx, &wanted.modes())?.is_empty() {
        let modes: &[&str] = match (wanted, flow) {
            (Slot::Endpoint, _) => &[DEFAULT],
            (_, Flow::Output) => &[DEFAULT, COMMUNICATIONS],
            (_, Flow::Input) => &[DEFAULT, COMMUNICATIONS, SPEECH],
        };
        journal.change(&fx, &wanted.modes(), Some(modes.to_vec().to_reg_value()))?;
    }
    journal.change(&fx, DISABLED, None)?;
    register(&tx, effect)?;
    tidy(&tx)?;
    tx.commit()
}

/// Deletes a key through its own handle. By its name, Windows would ask again for a permission that
/// Windows 10 gives nobody but itself on the keys of a device, even on those we have created.
fn delete(key: RegKey) -> io::Result<()> {
    unsafe { NtDeleteKey(HANDLE(key.raw_handle() as _)) }.ok().map_err(rustudio_system::os)
}

/// Gives a device its original values back from an entry of a journal, then deletes the entry.
fn give_back(
    device: &str,
    entry: &str,
    names: impl Fn(&RegKey) -> io::Result<Journal>,
    ours: fn(&str) -> bool,
    tx: &Transaction,
) -> io::Result<()> {
    let Some(key) = optional(machine().open_subkey_transacted_with_flags(entry, tx, KEY_ALL_ACCESS))? else {
        return Ok(());
    };
    // Windows may have forgotten the device since.
    if let Some(endpoint) = optional(machine().open_subkey_transacted(device, tx))?
        && optional(endpoint.open_subkey_transacted("FxProperties", tx))?.is_some()
    {
        let (fx, _) = effects(&endpoint, tx)?;
        names(&key)?.restore(&fx, ours)?;
        let info = fx.query_info()?;
        let created = key.get_value::<u32, _>("CreatedFx").unwrap_or(0) == 1;
        if created && info.values == 0 && info.sub_keys == 0 {
            delete(fx)?;
        }
    }
    for part in ["Before", "After", "Names"] {
        optional(key.delete_subkey_transacted(part, tx))?;
    }
    drop(key);
    machine().delete_subkey_transacted(entry, tx)
}

fn remove(flow: Flow, guid: &str, tx: &Transaction) -> io::Result<()> {
    let entry = format!(r"{JOURNAL}\{guid}");
    give_back(&path(flow, guid)?, &entry, |key| Journal::open(key, tx), is_effect, tx)
}

/// Removes the effect from a device and puts its original settings back.
pub fn detach(flow: Flow, guid: &str) -> io::Result<()> {
    let _privilege = Restore::acquire()?;
    let tx = Transaction::new()?;
    remove(flow, guid, &tx)?;
    tidy(&tx)?;
    tx.commit()
}

/// Removes the effect everywhere, in a single transaction.
pub fn detach_all() -> io::Result<()> {
    let all = managed()?;
    let _privilege = Restore::acquire()?;
    let tx = Transaction::new()?;
    all.iter().try_for_each(|(flow, guid)| remove(*flow, guid, &tx))?;
    tidy(&tx)?;
    tx.commit()
}

/// Removes the microphone effect of Rustudio 6. Returns the microphones it was on.
pub fn detach_old() -> io::Result<Vec<String>> {
    let Some(root) = optional(machine().open_subkey(OLD_JOURNAL))? else { return Ok(Vec::new()) };
    let all: Vec<String> = root.enum_keys().flatten().filter(|g| is_guid(g)).collect();
    drop(root);
    let _privilege = Restore::acquire()?;
    let tx = Transaction::new()?;
    for guid in &all {
        // The names of the changed values are written in the entry itself.
        let entry = format!(r"{OLD_JOURNAL}\{guid}");
        let journal = |key: &RegKey| {
            Ok(Journal {
                before: key.create_subkey_transacted("Before", &tx)?.0,
                after: key.create_subkey_transacted("After", &tx)?.0,
                names: machine().open_subkey_transacted(&entry, &tx)?,
            })
        };
        give_back(&path(Flow::Input, guid)?, &entry, journal, |g| g.eq_ignore_ascii_case(OLD_CLASS), &tx)?;
    }
    for key in [OLD_JOURNAL, r"SOFTWARE\Rustudio\Micro"] {
        optional(machine().delete_subkey_transacted(key, &tx))?;
    }
    unregister(&tx, OLD_CLASS)?;
    tx.commit()?;
    Ok(all)
}
