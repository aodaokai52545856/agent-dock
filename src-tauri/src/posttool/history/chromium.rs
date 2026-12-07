use super::Provider;
use crate::{platform, secret_box};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{mpsc, Mutex},
    time::{Duration, SystemTime},
};

const ORIGIN: &str = "file__0.indexeddb.leveldb";
const RESULT_LIMIT: usize = 34 * 1024 * 1024;
static READER: Mutex<()> = Mutex::new(());

pub(super) fn read_apifox(dir: &Path, body: bool) -> Result<Value, String> {
    read_snapshot(dir, Provider::Apifox, body)
}
pub(super) fn read_postman(dir: &Path, body: bool) -> Result<Value, String> {
    read_snapshot(dir, Provider::Postman, body)
}

fn browser() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let candidates: Vec<_> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|base| {
            [
                "Google/Chrome/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
            ]
            .map(|exe| Path::new(&base).join(exe))
        })
        .collect();
    #[cfg(target_os = "macos")]
    let candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ]
    .map(PathBuf::from);
    #[cfg(not(any(windows, target_os = "macos")))]
    let candidates = [
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/microsoft-edge",
        "/snap/bin/chromium",
    ]
    .map(PathBuf::from);
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "读取桌面 IndexedDB 需要本机安装 Chrome、Edge 或 Chromium。".into())
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

type Inventory = BTreeMap<PathBuf, (u64, SystemTime)>;

fn inventory(dir: &Path) -> Result<Inventory, String> {
    let parent = dir.parent().ok_or("IndexedDB 路径无效")?;
    let blob = dir.with_extension("blob");
    let mut pending = vec![(dir.to_owned(), false)];
    if blob.is_dir() {
        pending.push((blob, true));
    }
    let mut files = Inventory::new();
    let mut size = 0u64;
    let busy = |_| "读取 IndexedDB 快照失败，请退出来源客户端后重试。".to_string();
    while let Some((directory, blobs)) = pending.pop() {
        if linked(&fs::symlink_metadata(&directory).map_err(busy)?) {
            return Err("来源目录不能是文件链接。".into());
        }
        for entry in fs::read_dir(directory).map_err(busy)? {
            let entry = entry.map_err(busy)?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(busy)?;
            if linked(&meta) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if blobs && !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            if blobs && meta.is_dir() {
                pending.push((path, true));
                continue;
            }
            let table = name.split_once('.').is_some_and(|(n, ext)| {
                !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
                    && matches!(ext, "ldb" | "sst" | "log")
            });
            if meta.is_file()
                && (blobs || table || name == "CURRENT" || name.starts_with("MANIFEST-"))
            {
                size = size.saturating_add(meta.len());
                if size > 1024 * 1024 * 1024 || files.len() >= 30_000 {
                    return Err("IndexedDB 快照超过 1 GiB 或 30,000 个文件。".into());
                }
                files.insert(
                    path.strip_prefix(parent)
                        .map_err(|_| "IndexedDB 路径无效")?
                        .to_owned(),
                    (meta.len(), meta.modified().map_err(busy)?),
                );
            }
        }
    }
    Ok(files)
}

fn copy_origin(dir: &Path, to: &Path) -> Result<(), String> {
    if dir.file_name().and_then(|s| s.to_str()) != Some(ORIGIN) || !dir.join("CURRENT").is_file() {
        return Err("请选择桌面客户端的 file__0.indexeddb.leveldb 数据目录。".into());
    }
    let files = inventory(dir)?;
    let changed = "来源正在写入或快照不完整，请退出来源客户端后重试。";
    for (relative, &(len, _)) in &files {
        let mut input =
            fs::File::open(dir.parent().unwrap().join(relative)).map_err(|_| changed)?;
        let target = to.join(relative);
        fs::create_dir_all(target.parent().unwrap()).map_err(super::super::err)?;
        let mut output = fs::File::create(target).map_err(super::super::err)?;
        if io::copy(&mut (&mut input).take(len + 1), &mut output).map_err(|_| changed)? != len {
            return Err(changed.into());
        }
    }
    if files != inventory(dir)? {
        return Err(changed.into());
    }
    Ok(())
}

fn receive(stderr: impl Read, marker: &str, key: &[u8; 32]) -> Result<Value, String> {
    let bad = "浏览器返回的历史快照不完整。";
    let mut cipher = Vec::new();
    let mut index = 0;
    for line in BufReader::new(stderr).lines() {
        let line = line.map_err(|_| bad)?;
        let Some((_, tail)) = line.split_once(marker) else {
            continue;
        };
        let frame = tail.split('"').next().unwrap_or("");
        if let Some(error) = frame.strip_prefix("error:") {
            return Err(match error {
                "size" => "历史快照超过单次读取上限，可关闭请求正文后重试。",
                "format" => "所选数据库没有该客户端的发送历史表。",
                _ => "读取历史对象失败，请检查客户端版本或退出来源客户端后重试。",
            }
            .into());
        }
        let mut parts = frame.splitn(3, ':');
        let kind = parts.next();
        if parts.next().and_then(|n| n.parse::<usize>().ok()) != Some(index) {
            return Err(bad.into());
        }
        let chunk = secret_box::decode(parts.next().ok_or(bad)?).map_err(|_| bad)?;
        match kind {
            Some("data") if chunk.len() <= 2048 && cipher.len() + chunk.len() <= RESULT_LIMIT => {
                cipher.extend_from_slice(&chunk);
                index += 1;
            }
            Some("end") => {
                let plain = secret_box::open(key, &chunk, &cipher).map_err(|_| bad)?;
                return serde_json::from_slice(&plain).map_err(|_| bad.into());
            }
            _ => return Err(bad.into()),
        }
    }
    Err("浏览器未能完成历史读取，请检查本机 Chrome 或 Edge。".into())
}

fn run_reader(
    temp: &Path,
    profile: &Path,
    provider: Provider,
    body: bool,
    reader: &str,
) -> Result<Value, String> {
    let key = secret_box::random_master()?;
    let marker = format!("PTH-{}:", uuid::Uuid::new_v4());
    let config = json!({"provider":provider.name(), "includeBody":body, "marker":marker, "key":secret_box::encode(&key)});
    let projection = match provider {
        Provider::Postman => include_str!("postman_projection.js"),
        Provider::Apifox => include_str!("apifox_projection.js"),
    };
    let html = format!(
        r#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'"><script type="module">
{projection}
{reader}
const config = {config};
publishHistory(config).catch(e => console.info(config.marker + "error:" + (["format","size"].includes(e.message) ? e.message : "read")))
  .finally(() => setTimeout(() => window.close(), 100));
</script>"#
    );
    let page = temp.join("read.html");
    fs::write(&page, html).map_err(super::super::err)?;
    let mut command = Command::new(browser()?);
    platform::apply_no_window(&mut command);
    let mut child = command
        .args([
            "--headless",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-background-mode",
            "--no-proxy-server",
            "--disable-sync",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--host-resolver-rules=MAP * ~NOTFOUND",
            "--enable-logging=stderr",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(
            reqwest::Url::from_file_path(&page)
                .map_err(|_| "临时目录路径无效")?
                .as_str(),
        )
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "无法启动本地历史读取器")?;
    let stderr = child.stderr.take().unwrap();
    let (send, recv) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(receive(stderr, &marker, &key));
    });
    let result = recv
        .recv_timeout(Duration::from_secs(60))
        .map_err(|_| "读取历史超时，请退出来源客户端后重试。");
    let _ = child.kill();
    let _ = child.wait();
    result?
}

fn read_snapshot(dir: &Path, provider: Provider, body: bool) -> Result<Value, String> {
    let _guard = READER.lock().map_err(|_| "历史读取器暂不可用")?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("posttool-history-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let temp = builder.tempdir().map_err(super::super::err)?;
    let profile = temp.path().join("profile");
    copy_origin(dir, &profile.join("Default/IndexedDB"))?;
    run_reader(
        temp.path(),
        &profile,
        provider,
        body,
        include_str!("read_history.js"),
    )
}

#[cfg(test)]
#[path = "postman_indexeddb_test.rs"]
mod postman_indexeddb_test;
