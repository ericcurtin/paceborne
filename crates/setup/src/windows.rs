// SPDX-License-Identifier: Apache-2.0
use crate::Task;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{Interface, Result as WinResult, HSTRING, PCWSTR},
    Win32::{
        System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::{
            Shell::{IShellLinkW, ShellExecuteW, ShellLink},
            WindowsAndMessaging::{
                MessageBoxW, IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_OKCANCEL,
                MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, SW_SHOWNORMAL,
            },
        },
    },
};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Paceborne";
/// The system part that shows web pages inside apps, by its public number.
const WEB_VIEW: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const WEB_VIEW_PAGE: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const NO_WINDOW: u32 = 0x0800_0000;

pub fn run(task: Task, program: &Path, version: &str) {
    let result = if task.install { install(task, program, version) } else { uninstall(task) };
    if let Err(why) = result {
        if !task.quiet {
            show(&why, MB_OK | MB_ICONERROR);
        }
        std::process::exit(1);
    }
}

fn show(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    // SAFETY: both strings live until the call returns.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("Paceborne"), style) }
}

fn folder(name: &str) -> Result<PathBuf, String> {
    std::env::var_os(name).map(PathBuf::from).ok_or_else(|| format!("Windows does not name the folder {name}."))
}

fn home() -> Result<PathBuf, String> {
    Ok(folder("LOCALAPPDATA")?.join(r"Programs\Paceborne"))
}

fn link() -> Result<PathBuf, String> {
    Ok(folder("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\Paceborne.lnk"))
}

fn install(task: Task, program: &Path, version: &str) -> Result<(), String> {
    let question = format!("Install Paceborne {version} for your account?\n\nIt needs no administrator rights.");
    if !task.quiet && show(&question, MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
        return Ok(());
    }
    let dir = home()?;
    let to = dir.join("paceborne.exe");
    let failed = |e: &dyn std::fmt::Display| format!("Paceborne could not be installed: {e}");
    fs::create_dir_all(&dir).map_err(|e| failed(&e))?;
    let part = dir.join("paceborne.new");
    fs::copy(program, &part).map_err(|e| failed(&e))?;
    // A program that runs cannot be replaced, but it can be renamed.
    let old = dir.join("paceborne.old");
    let _ = fs::remove_file(&old);
    if to.exists() {
        fs::rename(&to, &old).map_err(|e| failed(&e))?;
    }
    if let Err(e) = fs::rename(&part, &to) {
        let _ = fs::rename(&old, &to);
        return Err(failed(&e));
    }
    let _ = fs::remove_file(&old);
    shortcut(&to, &link()?).map_err(|e| failed(&e))?;
    register(&to, version).map_err(|e| failed(&e))?;
    if task.quiet {
        return Ok(());
    }
    if !has_web_view() {
        let text = "Paceborne is installed, but it needs the Microsoft Edge WebView2 Runtime, which this computer does not have.\n\nOpen the page of Microsoft to download it?";
        if show(text, MB_YESNO | MB_ICONINFORMATION) == IDYES {
            open(WEB_VIEW_PAGE);
        }
        return Ok(());
    }
    Command::new(&to).spawn().map(drop).map_err(|e| failed(&e))
}

fn shortcut(program: &Path, link: &Path) -> WinResult<()> {
    // SAFETY: plain COM calls on this thread; every string lives until its call returns.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(program))?;
        shell.SetDescription(&HSTRING::from("Health, activity and training"))?;
        shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
    }
}

fn register(program: &Path, version: &str) -> windows_registry::Result<()> {
    let key = CURRENT_USER.create(ENTRY)?;
    let path = program.display();
    key.set_string("DisplayName", "Paceborne")?;
    key.set_string("DisplayVersion", version)?;
    key.set_string("Publisher", "The Paceborne authors")?;
    key.set_string("DisplayIcon", format!("{path}"))?;
    key.set_string("UninstallString", format!("\"{path}\" --uninstall"))?;
    key.set_string("QuietUninstallString", format!("\"{path}\" --uninstall --quiet"))?;
    key.set_string("URLInfoAbout", env!("CARGO_PKG_REPOSITORY"))?;
    let size = fs::metadata(program).map_or(0, |m| m.len() / 1024);
    key.set_u32("EstimatedSize", size as u32)?;
    key.set_u32("NoModify", 1)?;
    key.set_u32("NoRepair", 1)
}

fn has_web_view() -> bool {
    let filled = |v: windows_registry::Result<String>| v.is_ok_and(|v| !v.is_empty() && v != "0.0.0.0");
    let version = |key: windows_registry::Result<windows_registry::Key>| key.and_then(|k| k.get_string("pv"));
    filled(version(LOCAL_MACHINE.open(format!(r"SOFTWARE\WOW6432Node\{WEB_VIEW}"))))
        || filled(version(LOCAL_MACHINE.open(format!(r"SOFTWARE\{WEB_VIEW}"))))
        || filled(version(CURRENT_USER.open(format!(r"Software\{WEB_VIEW}"))))
}

fn open(page: &str) {
    // SAFETY: the strings live until the call returns.
    unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(page),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn uninstall(task: Task) -> Result<(), String> {
    let data = folder("APPDATA")?.join("Paceborne");
    let question =
        format!("Remove Paceborne from this computer?\n\nYour data stays in {}. Delete that folder if you do not want to keep it.", data.display());
    if !task.quiet && show(&question, MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
        return Ok(());
    }
    let dir = home()?;
    let _ = fs::remove_file(link()?);
    let _ = CURRENT_USER.remove_tree(ENTRY);
    // A program cannot delete itself, so a shell does it a moment after this one has ended.
    let _ = Command::new("cmd")
        .raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display()))
        .current_dir(std::env::temp_dir())
        .creation_flags(NO_WINDOW)
        .spawn();
    if !task.quiet {
        show("Paceborne was removed.", MB_OK | MB_ICONINFORMATION);
    }
    Ok(())
}
