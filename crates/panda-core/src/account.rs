use super::*;
use std::ptr::null_mut;
use windows_sys::Win32::Security::Credentials::*;

#[derive(Clone, Debug)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub url: String,
    pub managed: bool,
}
pub fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("PandaWinc")
}
fn normalized(raw: &str) -> Result<String> {
    let base = raw.trim().trim_end_matches('/');
    let parsed = url::Url::parse(base)?;
    if parsed.scheme() != "https"
        || parsed.host().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || base.contains('\\')
        || base.chars().any(char::is_whitespace)
    {
        return Err("Invalid HTTPS address".into());
    }
    Ok(
        if base.ends_with("/api/v1") || base.ends_with("/panda/v1") {
            base.to_owned()
        } else {
            format!("{base}/api/v1")
        },
    )
}
pub fn instances() -> Vec<Instance> {
    let mut out = vec![];
    for (dir, managed) in [
        (root().join("../nsvim-next/panda"), false),
        (root().join("instances"), true),
    ] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            if valid(&id).is_err() || root().join("hidden").join(&id).exists() {
                continue;
            }
            let Ok(meta) = read(&entry.path().join("workspace.json")) else {
                continue;
            };
            let Ok(url) = normalized(s(&meta, "url")) else {
                continue;
            };
            let name = fs::read_to_string(root().join("names").join(&id))
                .ok()
                .filter(|x| !x.is_empty())
                .or_else(|| {
                    meta["name"]
                        .as_str()
                        .filter(|x| !x.is_empty())
                        .map(String::from)
                })
                .unwrap_or_else(|| {
                    url::Url::parse(&url)
                        .unwrap()
                        .host_str()
                        .unwrap_or("Panda")
                        .to_string()
                });
            out.push(Instance {
                id,
                name,
                url,
                managed,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
pub fn selected() -> Option<Instance> {
    let entries = instances();
    match fs::read_to_string(root().join("active")) {
        Ok(id) => entries.into_iter().find(|i| i.id == id.trim()),
        Err(_) if entries.len() == 1 => entries.into_iter().next(),
        _ => None,
    }
}
pub fn home(id: &str) -> PathBuf {
    root().join(id).join("Connected")
}
fn wide(v: &str) -> Vec<u16> {
    v.encode_utf16().chain([0]).collect()
}
impl Instance {
    fn target(&self) -> Vec<u16> {
        wide(&if self.managed {
            format!("PandaWinc/{}/{}", self.id, self.url)
        } else {
            format!("{}.org.panda-note.desktop-next", self.url)
        })
    }
    fn store(&self, token: &str, user: &str) -> Result<()> {
        let mut key = self.target();
        let mut username = wide(if user.is_empty() { "Panda Note" } else { user });
        let mut bytes: Vec<u8> = token.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: key.as_mut_ptr(),
            UserName: username.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            CredentialBlob: bytes.as_mut_ptr(),
            CredentialBlobSize: bytes.len().try_into()?,
            ..Default::default()
        };
        // All buffers are kept alive through the synchronous credential call.
        if unsafe { CredWriteW(&cred, 0) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
    pub fn api(&self) -> Result<Api> {
        let mut p = null_mut();
        if unsafe { CredReadW(self.target().as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) } == 0 {
            return Err("Sign in required".into());
        }
        // CredReadW owns the backing allocation until CredFree.
        let bytes = unsafe {
            let n = (*p).CredentialBlobSize as usize;
            let v = if n > 0 {
                std::slice::from_raw_parts((*p).CredentialBlob, n).to_vec()
            } else {
                vec![]
            };
            CredFree(p.cast());
            v
        };
        let token = String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )?;
        if token.is_empty() {
            return Err("Empty credential".into());
        }
        Ok(Api::new(&self.url, token))
    }
    pub fn activate(&self) -> Result<()> {
        atomic(&root().join("active"), self.id.as_bytes())
    }
    pub fn rename(&self, name: &str) -> Result<()> {
        atomic(
            &root().join("names").join(valid(&self.id)?),
            name.trim().as_bytes(),
        )
    }
    pub fn forget(&self) -> Result<()> {
        // Never delete shared credentials of the legacy desktop client or the local notebook.
        if self.managed && unsafe { CredDeleteW(self.target().as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() != Some(1168) {
                return Err(e.into());
            }
        }
        atomic(&root().join("hidden").join(valid(&self.id)?), b"1")
    }
}
pub fn connect(fields: [String; 5]) -> Result<Instance> {
    let [name, address, username, password, token] = fields;
    let url = normalized(&address)?;
    let mut api = Api::new(&url, token.trim().into());
    if api.token.is_empty() {
        if username.trim().is_empty() || password.is_empty() {
            return Err("Missing credentials".into());
        }
        let result=api.post("/auth/login",json!({"username":username.trim(),"password":password,"device_id":uuid::Uuid::new_v4().to_string()}))?;
        api.token = result["session_token"]
            .as_str()
            .ok_or("Missing session")?
            .to_owned();
        let result = api.post(
            "/api-tokens",
            json!({"name":"Panda Note for Windows","scopes":[]}),
        )?;
        api.token = result["token"].as_str().ok_or("Missing token")?.to_owned();
    }
    api.get("/notebooks")?["items"]
        .as_array()
        .ok_or("Invalid server")?;
    let account = Instance {
        id: format!("instance-{}", uuid::Uuid::new_v4().simple()),
        name: name.trim().to_owned(),
        url,
        managed: true,
    };
    account.store(&api.token, &username)?;
    let metadata = json!({"url":account.url,"name":account.name});
    atomic(
        &root()
            .join("instances")
            .join(&account.id)
            .join("workspace.json"),
        &serde_json::to_vec(&metadata)?,
    )?;
    Ok(account)
}
