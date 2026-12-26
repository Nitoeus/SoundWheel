//! The module's registration and its place in a microphone's effect list.
//!
//! Every function takes the root key, so tests can work below `HKEY_CURRENT_USER`.

use std::io;
use std::path::Path;

use winreg::RegKey;
use winreg::enums::*;

/// Mixes sounds into the microphone. Must match the class ids in `native/`.
const MIC_CLSID: &str = "{B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A60}";
/// Headphone effect of the same DLL, used by the C# version of the app.
const HEADPHONE_CLSID: &str = "{B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A61}";
const MIC_NAME: &str = "SoundWheel Mic Mixer";
const HEADPHONE_NAME: &str = "SoundWheel Headphone Effects";
const AUDIO_PROCESSING_OBJECT: &str = "{FD7F2B29-24D0-4B5C-B177-592C39F9CA10}";

pub(super) const CAPTURE: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture";
const RENDER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
const CLASSES: &str = r"SOFTWARE\Classes\CLSID";
const OBJECTS: &str = r"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects";
/// What the settings were before the installation (shared with the C# version).
const STATE: &str = r"SOFTWARE\SoundWheel\MicModule\Endpoints";

// Endpoint effects (EFX) run once per microphone, before apps get the signal.
const EFX_LIST: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},15";
const EFX_SINGLE: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7";
const EFX_MODES: &str = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},7";
// Stream effects (SFX), used by old versions of the module.
const SFX_LIST: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},13";
const SFX_SINGLE: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5";
const SFX_MODES: &str = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},5";
/// 1 = audio enhancements are switched off.
const EFFECTS_DISABLED: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";
const RAW_SUPPORTED: &str = "{8943b373-388c-4395-b557-bc6dbaffafdb},2";

/// Signal modes the module runs in: default, communications, speech and raw (Discord).
const MODES: [&str; 4] = [
    "{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}",
    "{98951333-B9CD-48B1-A0A3-FF40682D73F7}",
    "{FC1CFC9B-B9D6-4CFA-B5E0-4BB2166878B2}",
    "{9E90EA20-B493-4FD1-A1A8-7E1361A956CF}",
];

// Names of the stored state.
const CREATED_LIST: &str = "CreatedEfxList";
const PREVIOUS_MODES: &str = "PreviousEfxModes";
const HAD_NO_MODES: &str = "HadNoEfxModes";
const PREVIOUS_DISABLED: &str = "PreviousDisableSysFx";
const NOT_SET: u32 = u32::MAX;

pub(super) fn root() -> RegKey {
    RegKey::predef(HKEY_LOCAL_MACHINE)
}

fn effects_path(devices: &str, endpoint: &str) -> String {
    format!(r"{devices}\{endpoint}\FxProperties")
}

/// Administrators may only read and set values here, not create keys.
fn open_effects(root: &RegKey, endpoint: &str) -> io::Result<RegKey> {
    root.open_subkey_with_flags(effects_path(CAPTURE, endpoint), KEY_READ | KEY_SET_VALUE)
}

fn list(key: &RegKey, name: &str) -> Option<Vec<String>> {
    let value = key.get_raw_value(name).ok()?;
    if value.vtype != REG_MULTI_SZ {
        return None;
    }
    key.get_value(name).ok()
}

fn number(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value(name).ok()
}

fn contains(list: &[String], id: &str) -> bool {
    list.iter().any(|x| x.trim().eq_ignore_ascii_case(id))
}

fn delete_value(key: &RegKey, name: &str) -> io::Result<()> {
    ignore_missing(key.delete_value(name))
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Endpoints below `devices` that use one of the module's effects.
pub(super) fn attached(root: &RegKey, devices: &str) -> Vec<String> {
    let id = if devices == CAPTURE {
        MIC_CLSID
    } else {
        HEADPHONE_CLSID
    };
    let Ok(key) = root.open_subkey(devices) else {
        return Vec::new();
    };
    let uses_module = |endpoint: &String| {
        root.open_subkey(effects_path(devices, endpoint))
            .is_ok_and(|effects| {
                [EFX_LIST, SFX_LIST]
                    .iter()
                    .any(|name| list(&effects, name).is_some_and(|l| contains(&l, id)))
            })
    };
    key.enum_keys()
        .filter_map(Result::ok)
        .filter(uses_module)
        .collect()
}

/// True when neither a microphone nor (from the C# version) headphones use the DLL.
pub(super) fn is_unused(root: &RegKey) -> bool {
    attached(root, CAPTURE).is_empty() && attached(root, RENDER).is_empty()
}

pub(super) fn supports_effects(root: &RegKey, endpoint: &str) -> bool {
    root.open_subkey(effects_path(CAPTURE, endpoint)).is_ok()
}

/// Installed, but Windows does not run it: effects are off, or it is an old installation
/// that apps using raw capture do not hear.
pub(super) fn is_ineffective(root: &RegKey, endpoint: &str) -> bool {
    root.open_subkey(effects_path(CAPTURE, endpoint))
        .is_ok_and(|effects| {
            number(&effects, EFFECTS_DISABLED).is_some_and(|v| v != 0)
                || !list(&effects, EFX_LIST).is_some_and(|l| contains(&l, MIC_CLSID))
        })
}

/// Registers the DLL as COM server and audio processing object.
pub(super) fn register(root: &RegKey, dll: &Path) -> io::Result<()> {
    for (id, name) in [(MIC_CLSID, MIC_NAME), (HEADPHONE_CLSID, HEADPHONE_NAME)] {
        let (class, _) = root.create_subkey(format!(r"{CLASSES}\{id}"))?;
        class.set_value("", &name)?;
        let (server, _) = class.create_subkey("InprocServer32")?;
        server.set_value("", &dll.as_os_str())?;
        server.set_value("ThreadingModel", &"Both")?;

        let (object, _) = root.create_subkey(format!(r"{OBJECTS}\{id}"))?;
        object.set_value("FriendlyName", &name)?;
        object.set_value("Copyright", &"Copyright (c) 2026 Nitoeus")?;
        object.set_value("APOInterface0", &AUDIO_PROCESSING_OBJECT)?;
        for (value, number) in [
            ("MajorVersion", 1u32),
            ("MinorVersion", 0),
            ("Flags", 0xE), // must match GetRegistrationProperties in the module
            ("MinInputConnections", 1),
            ("MaxInputConnections", 1),
            ("MinOutputConnections", 1),
            ("MaxOutputConnections", 1),
            ("MaxInstances", u32::MAX),
            ("NumAPOInterfaces", 1),
        ] {
            object.set_value(value, &number)?;
        }
    }
    Ok(())
}

pub(super) fn unregister(root: &RegKey) -> io::Result<()> {
    for id in [MIC_CLSID, HEADPHONE_CLSID] {
        ignore_missing(root.delete_subkey_all(format!(r"{CLASSES}\{id}")))?;
        ignore_missing(root.delete_subkey_all(format!(r"{OBJECTS}\{id}")))?;
    }
    Ok(())
}

/// Adds the module to the microphone's effects. Existing effects stay; the previous
/// settings are remembered once, by the first installation.
pub(super) fn attach(root: &RegKey, endpoint: &str) -> io::Result<()> {
    let effects = open_effects(root, endpoint)?;
    let (state, _) = root.create_subkey(format!(r"{STATE}\{endpoint}"))?;
    remove_stream_effect(root, &effects, &state, endpoint)?;

    let existing = list(&effects, EFX_LIST);
    if number(&state, CREATED_LIST).is_none() {
        state.set_value(CREATED_LIST, &u32::from(existing.is_none()))?;
    }
    let mut chain = existing.unwrap_or_else(|| {
        // With a list, Windows ignores the single effect: carry it over.
        let single = effects.get_value::<String, _>(EFX_SINGLE).ok();
        single
            .filter(|s| !s.trim().is_empty())
            .into_iter()
            .collect()
    });

    let modes = list(&effects, EFX_MODES);
    if list(&state, PREVIOUS_MODES).is_none() && number(&state, HAD_NO_MODES).is_none() {
        match &modes {
            Some(modes) => state.set_value(PREVIOUS_MODES, modes)?,
            None => state.set_value(HAD_NO_MODES, &1u32)?,
        }
    }
    let disabled = number(&effects, EFFECTS_DISABLED);
    if number(&state, PREVIOUS_DISABLED).is_none() {
        state.set_value(PREVIOUS_DISABLED, &disabled.unwrap_or(NOT_SET))?;
    }

    // Everything needed to undo is stored; now the changes.
    if !contains(&chain, MIC_CLSID) {
        chain.push(MIC_CLSID.to_owned());
    }
    effects.set_value(EFX_LIST, &chain)?;
    effects.set_value(EFX_MODES, &merge_modes(modes.unwrap_or_default()))?;
    if disabled.is_some_and(|v| v != 0) {
        effects.set_value(EFFECTS_DISABLED, &0u32)?;
    }
    Ok(())
}

fn merge_modes(mut modes: Vec<String>) -> Vec<String> {
    for mode in MODES {
        if !contains(&modes, mode) {
            modes.push(mode.to_owned());
        }
    }
    modes
}

/// Removes the module and restores the previous settings.
pub(super) fn detach(root: &RegKey, endpoint: &str) -> io::Result<()> {
    let state_path = format!(r"{STATE}\{endpoint}");
    match open_effects(root, endpoint) {
        Ok(effects) => {
            let (state, _) = root.create_subkey(&state_path)?;
            remove_stream_effect(root, &effects, &state, endpoint)?;
            let created = number(&state, CREATED_LIST) == Some(1);
            remove_from_list(&effects, EFX_LIST, EFX_SINGLE, created)?;
            restore_modes(&effects, EFX_MODES, &state, PREVIOUS_MODES, HAD_NO_MODES)?;
            match number(&state, PREVIOUS_DISABLED) {
                Some(NOT_SET) => delete_value(&effects, EFFECTS_DISABLED)?,
                Some(value) => effects.set_value(EFFECTS_DISABLED, &value)?,
                None => {}
            }
        }
        // The microphone no longer exists: only our notes are left.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    ignore_missing(root.delete_subkey_all(state_path))
}

/// Takes the module out of an effect list. A list we created is deleted again, unless
/// another program added effects to it.
fn remove_from_list(effects: &RegKey, name: &str, single: &str, created: bool) -> io::Result<()> {
    let Some(mut chain) = list(effects, name).filter(|l| contains(l, MIC_CLSID)) else {
        return Ok(());
    };
    chain.retain(|x| !x.trim().eq_ignore_ascii_case(MIC_CLSID));
    let original = effects.get_value::<String, _>(single).unwrap_or_default();
    if created && chain.iter().all(|x| x.eq_ignore_ascii_case(&original)) {
        delete_value(effects, name)
    } else {
        effects.set_value(name, &chain)
    }
}

fn restore_modes(
    effects: &RegKey,
    name: &str,
    state: &RegKey,
    previous: &str,
    had_none: &str,
) -> io::Result<()> {
    if let Some(modes) = list(state, previous) {
        effects.set_value(name, &modes)
    } else if number(state, had_none) == Some(1) {
        delete_value(effects, name)
    } else {
        Ok(())
    }
}

/// Undoes what very old versions did (module as stream effect), or it would run twice.
fn remove_stream_effect(
    root: &RegKey,
    effects: &RegKey,
    state: &RegKey,
    endpoint: &str,
) -> io::Result<()> {
    let created = number(state, "CreatedCompositeList") == Some(1);
    remove_from_list(effects, SFX_LIST, SFX_SINGLE, created)?;
    restore_modes(
        effects,
        SFX_MODES,
        state,
        "PreviousSfxModes",
        "HadNoSfxModes",
    )?;
    if let Ok(raw) = state.get_raw_value("PreviousRawSupport") {
        let path = format!(r"{CAPTURE}\{endpoint}\Properties");
        let restored = root
            .open_subkey_with_flags(path, KEY_READ | KEY_SET_VALUE)
            .and_then(|properties| properties.set_raw_value(RAW_SUPPORTED, &raw));
        if let Err(e) = restored {
            log::warn!("Raw capture setting could not be restored: {e}");
            return Ok(()); // keep the note for the next attempt
        }
    }
    for name in [
        "CreatedCompositeList",
        "PreviousSfxModes",
        "HadNoSfxModes",
        "PreviousRawSupport",
    ] {
        delete_value(state, name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIC: &str = "{11111111-2222-3333-4444-555555555555}";
    const OTHER: &str = "{AAAAAAAA-0000-0000-0000-000000000001}";
    const SINGLE: &str = "{AAAAAAAA-0000-0000-0000-000000000002}";

    /// Private copy of the registry layout below HKEY_CURRENT_USER.
    struct TestRoot(RegKey, String);

    impl TestRoot {
        fn new(name: &str) -> Self {
            let path = format!(r"Software\SoundWheelTests\{name}-{}", std::process::id());
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&path)
                .unwrap();
            key.create_subkey(effects_path(CAPTURE, MIC)).unwrap();
            Self(key, path)
        }

        fn effects(&self) -> RegKey {
            open_effects(&self.0, MIC).unwrap()
        }

        /// All values of the effects key.
        fn dump(&self) -> Vec<(String, Vec<u8>)> {
            let mut values: Vec<_> = self
                .effects()
                .enum_values()
                .map(|v| v.unwrap())
                .map(|(name, value)| (name, value.bytes.into_owned()))
                .collect();
            values.sort();
            values
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let user = RegKey::predef(HKEY_CURRENT_USER);
            let _ = user.delete_subkey_all(&self.1);
            let _ = user.delete_subkey(r"Software\SoundWheelTests"); // only when empty
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn install_and_uninstall_leave_no_trace() {
        let t = TestRoot::new("plain");
        let before = t.dump();
        assert!(attached(&t.0, CAPTURE).is_empty());
        attach(&t.0, MIC).unwrap();
        attach(&t.0, MIC).unwrap(); // repair
        assert_eq!(attached(&t.0, CAPTURE), [MIC]);
        assert_eq!(list(&t.effects(), EFX_LIST), Some(strings(&[MIC_CLSID])));
        assert_eq!(list(&t.effects(), EFX_MODES), Some(strings(&MODES)));
        assert!(!is_ineffective(&t.0, MIC));
        detach(&t.0, MIC).unwrap();
        assert_eq!(t.dump(), before);
        assert!(is_unused(&t.0));
        assert!(t.0.open_subkey(format!(r"{STATE}\{MIC}")).is_err());
    }

    #[test]
    fn other_effects_and_settings_are_restored() {
        let t = TestRoot::new("others");
        let fx = t.effects();
        fx.set_value(EFX_LIST, &strings(&[OTHER])).unwrap();
        fx.set_value(EFX_MODES, &strings(&[&MODES[0].to_lowercase()]))
            .unwrap();
        fx.set_value(EFFECTS_DISABLED, &1u32).unwrap();
        let before = t.dump();
        attach(&t.0, MIC).unwrap();
        assert_eq!(list(&fx, EFX_LIST), Some(strings(&[OTHER, MIC_CLSID])));
        assert_eq!(list(&fx, EFX_MODES).unwrap().len(), 4);
        assert_eq!(number(&fx, EFFECTS_DISABLED), Some(0));
        // Windows switches effects off after a crash; that is not the user's setting.
        fx.set_value(EFFECTS_DISABLED, &1u32).unwrap();
        assert!(is_ineffective(&t.0, MIC));
        attach(&t.0, MIC).unwrap();
        detach(&t.0, MIC).unwrap();
        assert_eq!(t.dump(), before);
    }

    #[test]
    fn a_single_effect_is_carried_into_the_list() {
        let t = TestRoot::new("single");
        t.effects().set_value(EFX_SINGLE, &SINGLE).unwrap();
        let before = t.dump();
        attach(&t.0, MIC).unwrap();
        assert_eq!(
            list(&t.effects(), EFX_LIST),
            Some(strings(&[SINGLE, MIC_CLSID]))
        );
        detach(&t.0, MIC).unwrap();
        assert_eq!(t.dump(), before);
    }

    #[test]
    fn old_stream_effect_installations_are_replaced() {
        let t = TestRoot::new("old");
        let fx = t.effects();
        fx.set_value(SFX_LIST, &strings(&[MIC_CLSID])).unwrap();
        fx.set_value(SFX_MODES, &strings(&MODES)).unwrap();
        let (state, _) = t.0.create_subkey(format!(r"{STATE}\{MIC}")).unwrap();
        state.set_value("CreatedCompositeList", &1u32).unwrap();
        state.set_value("HadNoSfxModes", &1u32).unwrap();
        assert!(is_ineffective(&t.0, MIC));
        attach(&t.0, MIC).unwrap();
        assert!(list(&fx, SFX_LIST).is_none() && list(&fx, SFX_MODES).is_none());
        assert!(!is_ineffective(&t.0, MIC));
        detach(&t.0, MIC).unwrap();
        assert!(t.dump().is_empty());
    }

    #[test]
    fn registration_round_trip() {
        let t = TestRoot::new("classes");
        register(&t.0, Path::new(r"C:\x\SoundWheelApo.dll")).unwrap();
        let server =
            t.0.open_subkey(format!(r"{CLASSES}\{MIC_CLSID}\InprocServer32"))
                .unwrap();
        assert_eq!(
            server.get_value::<String, _>("").unwrap(),
            r"C:\x\SoundWheelApo.dll"
        );
        unregister(&t.0).unwrap();
        unregister(&t.0).unwrap();
        assert!(t.0.open_subkey(format!(r"{OBJECTS}\{MIC_CLSID}")).is_err());
        assert!(!supports_effects(&t.0, OTHER));
        detach(&t.0, OTHER).unwrap();
    }
}
