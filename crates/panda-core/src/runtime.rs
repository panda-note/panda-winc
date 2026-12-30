//! Session owner. The UI process opens the local cache while this process syncs it.
use super::*;
use std::process::Command;
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::RegisterHotKey, WindowsAndMessaging::*};

fn images(api: Api, root: PathBuf, cache: PathBuf) -> Result<()> {
    let origin = url::Url::parse(&api.url)?.origin().ascii_serialization();
    let re = regex::Regex::new(&format!(
        r"(?:{}|{}/api/v1)/resources/([\w-]+)/blob\b",
        regex::escape(&api.url),
        regex::escape(&origin)
    ))?;
    let mut seen = std::collections::HashMap::new();
    loop {
        for dir in [&root, &root.join("Local")] {
            for e in fs::read_dir(dir)?.flatten() {
                let path = e.path();
                if !path.extension().is_some_and(|x| x == "md") {
                    continue;
                }
                let Ok(time) = e.metadata().and_then(|m| m.modified()) else {
                    continue;
                };
                if seen.get(&path) == Some(&time) {
                    continue;
                }
                let Ok(body) = fs::read_to_string(&path) else {
                    continue;
                };
                let mut complete = true;
                for m in re.captures_iter(&body) {
                    let key = m[0].bytes().fold(0xcbf29ce484222325u64, |a, b| {
                        (a ^ u64::from(b)).wrapping_mul(0x100000001b3)
                    });
                    let dest = cache.join(format!("{key:016x}.png"));
                    if dest.exists() {
                        continue;
                    }
                    let Ok(data) = api.bytes(
                        "GET",
                        &format!("/resources/{}/blob", &m[1]),
                        V::Null,
                        20_000_000,
                    ) else {
                        complete = false;
                        continue;
                    };
                    if [
                        b"\x89PNG".as_slice(),
                        b"\xff\xd8\xff",
                        b"GIF8",
                        b"RIFF",
                        b"BM",
                    ]
                    .iter()
                    .any(|x| data.starts_with(x))
                    {
                        complete &= atomic(&dest, &data).is_ok();
                    }
                }
                if complete {
                    seen.insert(path, time);
                }
            }
        }
        thread::sleep(Duration::from_secs(12));
    }
}
fn capture(home: PathBuf, pid: u32) {
    // The hotkey is owned by this thread's message queue, released on exit.
    unsafe {
        let mut msg = std::mem::zeroed();
        if RegisterHotKey(std::ptr::null_mut(), 1, 0x4006, 0x20) == 0 {
            return;
        }
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                AllowSetForegroundWindow(pid);
                let _ = atomic(&home.join("quick-request"), b"");
            }
        }
    }
}
pub fn open_instance(instance: &Instance) -> Result<()> {
    instance.api()?;
    instance.activate()?;
    Command::new(std::env::current_exe()?)
        .env_remove("PANDA_HOME")
        .env_remove("PANDA_SETTINGS")
        .env("PANDA_INSTANCE", &instance.id)
        .spawn()?;
    Ok(())
}
// Only accept the legacy capture endpoint. Never forward URL text to the editor.
fn capture_uri(arg: &str) -> bool {
    let base = arg.split_once('?').map_or(arg, |(base, _)| base);
    base.strip_suffix('/')
        .unwrap_or(base)
        .eq_ignore_ascii_case("panda-note://capture")
}

fn notify_window(home: &Path, capture: bool) -> Result<()> {
    if let Some(pid) = fs::read_to_string(home.join("ui.pid"))
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&id| id != 0 && id != u32::MAX)
    {
        // Give the existing UI permission to focus the window requested by the caller.
        unsafe {
            AllowSetForegroundWindow(pid);
        }
    }
    atomic(
        &home.join(if capture {
            "quick-request"
        } else {
            "activate-window"
        }),
        b"",
    )
}

pub fn launch() -> Result<()> {
    let wants_capture = std::env::args_os()
        .skip(1)
        .any(|a| a.to_str().is_some_and(capture_uri));
    let account = match std::env::var("PANDA_INSTANCE") {
        Ok(id) => Some(
            instances()
                .into_iter()
                .find(|x| x.id == id)
                .ok_or("Missing instance")?,
        ),
        Err(_) => selected(),
    };
    let home = home(account.as_ref().map_or("welcome", |a| a.id.as_str()));
    let root = home.join("Notes");
    for dir in ["Notes/Local", "Tasks/Local"] {
        fs::create_dir_all(home.join(dir))?;
    }
    let lock = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(home.join("session.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            notify_window(&home, wants_capture && account.is_some())?;
            return Ok(());
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
    }
    let exe = std::env::current_exe()?;
    let data = exe
        .parent()
        .ok_or("Missing executable directory")?
        .join("data");
    fs::create_dir_all(&data)?;
    let index = home.join("index.tsv");
    if !index.exists() {
        atomic(&index, b"")?;
    }
    let state = home.join("sync.txt");
    if account.is_some() {
        atomic(&state, b"Connecting")?;
    }
    let mut cmd = Command::new(exe);
    cmd.arg("--new-instance")
        .arg(&root)
        .current_dir(&root)
        .env("PANDA_HOME", &home);
    if let Some(first) = fs::read_to_string(index)?
        .lines()
        .filter_map(|l| l.strip_prefix("N\t")?.split('\t').next())
        .map(|s| root.join(s))
        .find(|p| {
            p.is_file()
                && p.canonicalize()
                    .is_ok_and(|p| root.canonicalize().is_ok_and(|r| p.starts_with(r)))
        })
    {
        cmd.arg(first);
    }
    if account.is_none() || std::env::args_os().any(|a| a == "--settings") {
        cmd.env("PANDA_SETTINGS", "1");
    }
    let mut child = cmd.spawn()?;
    let _ = atomic(&home.join("ui.pid"), child.id().to_string().as_bytes());
    if wants_capture && account.is_some() {
        notify_window(&home, true)?;
    }
    let Some(account) = account else {
        child.wait()?;
        return Ok(());
    };
    let pid = child.id();
    let h = home.clone();
    thread::spawn(move || capture(h, pid));
    let (api, mut sync) = loop {
        if let Ok(api) = account.api()
            && let Ok(sync) = Sync::open(api.clone(), home.clone())
        {
            break (api, sync);
        }
        let _ = atomic(&state, b"Check instance or cache");
        for _ in 0..10 {
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            thread::sleep(Duration::from_secs(1));
        }
    };
    thread::spawn(move || {
        let _ = images(api, root, data.join("cache/markdown-images"));
    });
    let mut next = Instant::now();
    let mut ready = home.join("base.json").exists();
    loop {
        let closed = child.try_wait()?.is_some();
        let force = fs::remove_file(home.join("refresh")).is_ok();
        let result = (|| -> Result<()> {
            if ready {
                sync.push()?;
            }
            if !closed && (force || Instant::now() >= next) {
                next = Instant::now() + Duration::from_secs(45);
                sync.pull()?;
                ready = true;
            }
            Ok(())
        })();
        let status = if result.is_ok() && ready {
            sync.status()
        } else {
            "Offline · Retry"
        };
        if fs::read_to_string(&state).as_deref().ok() != Some(status) {
            let _ = atomic(&state, status.as_bytes());
        }
        if closed {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1200));
    }
}
pub fn run_launcher() {
    if launch().is_err() {
        let msg: Vec<_> = "Could not start Panda Note. Check your instance and local cache.\0"
            .encode_utf16()
            .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                std::ptr::null(),
                MB_ICONERROR,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_protocol_routes_only_the_registered_action() {
        for arg in [
            "panda-note://capture",
            "PANDA-NOTE://Capture/",
            "panda-note://capture?source=raycast",
        ] {
            assert!(capture_uri(arg));
        }
        for arg in [
            "panda-note://capture.test",
            "panda-note://capture/other",
            "panda-note://capture@host",
            "https://capture",
        ] {
            assert!(!capture_uri(arg));
        }
        let dir = tempfile::tempdir().unwrap();
        notify_window(dir.path(), true).unwrap();
        assert!(dir.path().join("quick-request").is_file());
        assert!(!dir.path().join("activate-window").exists());
    }
}
