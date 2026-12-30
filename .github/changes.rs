//! Select affected packages and their reverse dependencies from Cargo metadata.
use std::{collections::BTreeSet, env, io, process::Command};
fn main() {
    let mut packages = Vec::new();
    for line in io::stdin().lines() {
        let mut parts = line
            .unwrap()
            .split('\t')
            .map(String::from)
            .collect::<Vec<_>>()
            .into_iter();
        let dir = parts.next().unwrap();
        let name = parts.next().unwrap();
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        packages.push((dir + "/", name, parts.collect::<Vec<_>>()));
    }
    assert!(!packages.is_empty());
    let mut all = env::var("GITHUB_EVENT_NAME").as_deref() != Ok("pull_request");
    let mut fmt = false;
    let mut remote = false;
    let mut affected = BTreeSet::new();
    if !all {
        let diff = Command::new("git")
            .args([
                "diff",
                "--name-only",
                "-z",
                &format!(
                    "{}...{}",
                    env::var("BASE").unwrap(),
                    env::var("HEAD").unwrap()
                ),
            ])
            .output()
            .unwrap();
        assert!(diff.status.success());
        for path in String::from_utf8_lossy(&diff.stdout).split_terminator('\0') {
            remote |= matches!(
                path,
                "crates/winc-backend/src/remote.rs" | ".github/workflows/ci.yml"
            ) || path.starts_with("crates/winc-backend/src/remote/")
                || path.starts_with("crates/winc-server/");
            match path {
                "rustfmt.toml" => fmt = true,
                "VERSION" => {
                    affected.insert("winc-version".to_owned());
                }
                "release/windows/installer.nsi" => {
                    affected.insert("xtask".to_owned());
                }
                "release/windows/conpty.ps1" => {
                    affected.insert("winc-pty".to_owned());
                }
                ".github/workflows/ci.yml" | ".github/changes.rs" => all = true,
                "LICENSE" | "NOTICE" | ".gitignore" => {}
                _ if packages.iter().any(|(dir, _, _)| path.starts_with(dir)) => {
                    affected.insert(
                        packages
                            .iter()
                            .find(|(dir, _, _)| path.starts_with(dir))
                            .unwrap()
                            .1
                            .clone(),
                    );
                }
                _ if path.ends_with(".md")
                    || [".github/", "release/", ".winc/"]
                        .iter()
                        .any(|dir| path.starts_with(dir)) => {}
                _ => all = true,
            }
        }
    }
    loop {
        let n = affected.len();
        for (_, name, deps) in &packages {
            if all || deps.iter().any(|d| affected.contains(d)) {
                affected.insert(name.clone());
            }
        }
        if n == affected.len() {
            break;
        }
    }
    let code = !affected.is_empty();
    let args = if affected.len() == packages.len() {
        "--workspace".into()
    } else {
        affected
            .iter()
            .map(|n| format!("-p {n}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let linux = ["winc-app", "winc-preview", "winc-pty"]
        .iter()
        .any(|&n| affected.contains(n));
    println!(
        "format={}\ncode={code}\npackages={args}\nlinux_packages={linux}\npty={}\nremote={remote}",
        code || fmt,
        affected.contains("winc-pty")
    );
}
