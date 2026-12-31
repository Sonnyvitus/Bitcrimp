//! Zeigt Dateien und Ordner im Windows Explorer an.
//!
//! `explorer.exe /select,…` kennt nur Pfade bis 259 Zeichen und öffnet bei längeren
//! kommentarlos die Startansicht. Lange Pfade werden deshalb stückweise über die Shell
//! aufgelöst: erst der längste Ordner, den sie direkt kennt, dann der Rest relativ dazu.

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr;

/// Ab dieser Länge (inklusive Nullzeichen) scheitert `explorer.exe` an einem Pfad.
const MAX_PATH: usize = 260;

type HResult = i32;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const IID_ISHELL_FOLDER: Guid = Guid(0x0002_14E6, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const COINIT_APARTMENTTHREADED: u32 = 0x2;

/// Anfang der `IShellFolder`-Methodentabelle, mehr wird hier nicht gebraucht.
#[repr(C)]
struct ShellFolderVtbl {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    parse_display_name: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *const u16,
        *mut u32,
        *mut *mut c_void,
        *mut u32,
    ) -> HResult,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HResult;
    fn CoUninitialize();
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHParseDisplayName(
        name: *const u16,
        bind_ctx: *mut c_void,
        pidl: *mut *mut c_void,
        attrs_in: u32,
        attrs_out: *mut u32,
    ) -> HResult;
    fn SHBindToObject(
        parent: *mut c_void,
        pidl: *const c_void,
        bind_ctx: *mut c_void,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult;
    fn SHOpenFolderAndSelectItems(
        folder: *const c_void,
        count: u32,
        items: *const *const c_void,
        flags: u32,
    ) -> HResult;
    fn ILCombine(first: *const c_void, second: *const c_void) -> *mut c_void;
    fn ILFree(pidl: *mut c_void);
}

struct ComGuard(bool);

impl ComGuard {
    fn new() -> Self {
        // Ein Fehler heißt: COM läuft in diesem Thread schon in anderem Modus. Das genügt.
        Self(unsafe { CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED) } >= 0)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Shell-Kennung (PIDL) eines Eintrags, wird beim Verwerfen freigegeben.
struct ItemId(*mut c_void);

impl Drop for ItemId {
    fn drop(&mut self) {
        unsafe { ILFree(self.0) };
    }
}

fn check(hr: HResult) -> io::Result<()> {
    if hr >= 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(hr))
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn is_long(path: &Path) -> bool {
    path.as_os_str().encode_wide().count() + 1 > MAX_PATH
}

fn parse_absolute(path: &Path) -> io::Result<ItemId> {
    let name = wide(path);
    let mut pidl = ptr::null_mut();
    check(unsafe {
        SHParseDisplayName(name.as_ptr(), ptr::null_mut(), &mut pidl, 0, ptr::null_mut())
    })?;
    Ok(ItemId(pidl))
}

fn parse_child(parent: &ItemId, name: &Path) -> io::Result<ItemId> {
    let name = wide(name);
    let mut folder: *mut c_void = ptr::null_mut();
    let mut child = ptr::null_mut();
    unsafe {
        check(SHBindToObject(
            ptr::null_mut(),
            parent.0,
            ptr::null_mut(),
            &IID_ISHELL_FOLDER,
            &mut folder,
        ))?;
        let vtbl = &**folder.cast::<*const ShellFolderVtbl>();
        let hr = (vtbl.parse_display_name)(
            folder,
            ptr::null_mut(),
            ptr::null_mut(),
            name.as_ptr(),
            ptr::null_mut(),
            &mut child,
            ptr::null_mut(),
        );
        (vtbl.release)(folder);
        check(hr)?;
        let child = ItemId(child);
        let full = ILCombine(parent.0, child.0);
        if full.is_null() {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        Ok(ItemId(full))
    }
}

/// Löst einen Pfad beliebiger Länge auf. COM muss im Thread bereits laufen.
fn resolve(path: &Path) -> io::Result<ItemId> {
    if !is_long(path) {
        return parse_absolute(path);
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    parse_child(&resolve(parent)?, Path::new(name))
}

/// Öffnet den übergeordneten Ordner und markiert den Eintrag darin.
pub fn select(path: &Path) -> io::Result<()> {
    let _com = ComGuard::new();
    let item = resolve(path)?;
    // Ohne Unterliste gilt die Kennung selbst als der zu markierende Eintrag.
    check(unsafe { SHOpenFolderAndSelectItems(item.0, 0, ptr::null(), 0) })
}

/// Öffnet einen Ordner. Ist sein Pfad zu lang für `explorer.exe`, wird er in seinem
/// übergeordneten Ordner markiert.
pub fn open_dir(path: &Path) -> io::Result<()> {
    if is_long(path) {
        return select(path);
    }
    // Immer in Anführungszeichen: Ohne sie trennt der Explorer den Pfad an Kommas.
    Command::new("explorer.exe")
        .raw_arg(format!("\"{}\"", path.display()))
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_short_and_long_paths() {
        let _com = ComGuard::new();
        let root = tempfile::tempdir().unwrap();

        let short = root.path().join("Kurz, mit Komma & Ümlaut.mkv");
        std::fs::write(&short, b"x").unwrap();
        assert!(resolve(&short).is_ok());

        // Nur der Dateiname sprengt die Grenze.
        let dir = root.path().join("a".repeat(100));
        std::fs::create_dir(&dir).unwrap();
        let long_file = dir.join(format!("{} [WEBDL-1080p].mkv", "b".repeat(200)));
        std::fs::write(&long_file, b"x").unwrap();
        assert!(is_long(&long_file));
        assert!(resolve(&long_file).is_ok());

        // Schon die Ordner sprengen die Grenze.
        let deep = dir.join("c".repeat(150)).join("d".repeat(150));
        std::fs::create_dir_all(&deep).unwrap();
        let deep_file = deep.join("film.mkv");
        std::fs::write(&deep_file, b"x").unwrap();
        assert!(is_long(&deep));
        assert!(resolve(&deep_file).is_ok());

        assert!(resolve(&deep.join("fehlt.mkv")).is_err());
    }

    /// Öffnet ein echtes Fenster: `BITCRIMP_REVEAL=<Pfad> cargo test … -- --ignored`.
    #[test]
    #[ignore]
    fn selects_real_file() {
        let path = std::env::var("BITCRIMP_REVEAL").unwrap();
        select(Path::new(&path)).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
