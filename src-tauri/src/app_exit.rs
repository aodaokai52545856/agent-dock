use crate::{
    dsh_web, omp_rpc,
    process_tree::ProcessTree,
    pty::{LivePtyInfo, PtyHub},
    version_tasks,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    process::{Child, Command, ExitStatus},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, LazyLock, Mutex, RwLock, RwLockReadGuard,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

const OPEN: u8 = 0;
const CHECKING: u8 = 1;
const REVIEW: u8 = 2;
const APPROVED: u8 = 3;
static PHASE: AtomicU8 = AtomicU8::new(OPEN);
static LAUNCHES: RwLock<()> = RwLock::new(());

/// Hold through spawn and registration. Exit waits for launches already in flight.
pub fn starting() -> Result<RwLockReadGuard<'static, ()>, String> {
    let guard = LAUNCHES.read().map_err(|e| e.to_string())?;
    if PHASE.load(Ordering::SeqCst) != OPEN {
        return Err("Agent Dock 正在退出，请先取消退出再打开窗口。".into());
    }
    Ok(guard)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitWindow {
    id: String,
    title: String,
    project_id: Option<String>,
    account: Option<String>,
}

impl From<LivePtyInfo> for ExitWindow {
    fn from(info: LivePtyInfo) -> Self {
        Self {
            id: info.pty_id,
            title: info.title,
            project_id: Some(info.project_id),
            account: info.account.map(|a| a.name),
        }
    }
}

struct LoginWindow {
    title: String,
    child: Child,
    tree: ProcessTree,
}
static LOGINS: LazyLock<Mutex<HashMap<String, LoginWindow>>> = LazyLock::new(Default::default);

/// Interactive logins open their own OS consoles, outside of the PTY hub.
pub fn run_login(
    cmd: &mut Command,
    title: String,
    cancel: impl Fn() -> Option<&'static str>,
) -> Result<ExitStatus, String> {
    let id = format!("login-{}", uuid::Uuid::new_v4());
    {
        let _launch = starting()?;
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(cmd, 0);
        let mut logins = LOGINS.lock().map_err(|e| e.to_string())?;
        let child = cmd.spawn().map_err(|e| format!("无法启动登录窗口：{e}"))?;
        logins.insert(
            id.clone(),
            LoginWindow {
                title,
                tree: ProcessTree::attach(Some(child.id())),
                child,
            },
        );
    }
    loop {
        {
            let mut logins = LOGINS.lock().map_err(|e| e.to_string())?;
            let login = logins.get_mut(&id).ok_or("登录窗口已关闭。")?;
            if let Some(reason) = cancel() {
                login.tree.terminate(&mut login.child)?;
                logins.remove(&id);
                return Err(reason.into());
            }
            if let Some(status) = login.child.try_wait().map_err(|e| e.to_string())? {
                login.tree.terminate(&mut login.child)?;
                logins.remove(&id);
                return Ok(status);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn close_login(id: &str) -> Result<(), String> {
    let mut logins = LOGINS.lock().map_err(|e| e.to_string())?;
    if let Some(window) = logins.get_mut(id) {
        window.tree.terminate(&mut window.child)?;
        logins.remove(id);
    }
    Ok(())
}

pub fn close_remaining_logins() {
    let ids: Vec<_> = LOGINS.lock().unwrap().keys().cloned().collect();
    for id in ids {
        let _ = close_login(&id);
    }
}

fn windows(app: &AppHandle) -> Vec<ExitWindow> {
    let mut result: Vec<_> = app
        .state::<Arc<PtyHub>>()
        .list()
        .into_iter()
        .chain(app.state::<Arc<dsh_web::Hub>>().list())
        .chain(omp_rpc::global().owned_windows())
        .map(ExitWindow::from)
        .collect();
    let mut logins = LOGINS.lock().unwrap();
    // The login worker consumes the exit status, so leave its registration in place.
    result.extend(logins.iter_mut().filter_map(|(id, window)| {
        if window.tree.reap(&mut window.child) {
            return None;
        }
        Some(ExitWindow {
            id: id.clone(),
            title: window.title.clone(),
            project_id: None,
            account: None,
        })
    }));
    result.sort_by(|a, b| (&a.project_id, &a.title, &a.id).cmp(&(&b.project_id, &b.title, &b.id)));
    result
}

/// Both the native title bar and system quit requests pass here before destruction.
pub fn request(app: &AppHandle, background_installer: bool) -> bool {
    if PHASE.load(Ordering::SeqCst) == APPROVED {
        return true;
    }
    if background_installer && app.state::<Arc<version_tasks::Hub>>().running() {
        if let Some(win) = app.get_window("main") {
            let _ = win.minimize();
        }
        return false;
    }
    if PHASE
        .compare_exchange(OPEN, CHECKING, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let app = app.clone();
        let _ = app.emit_to("main", "app-exit-checking", ());
        tauri::async_runtime::spawn_blocking(move || {
            // No new launches can pass starting() while we check the three hubs and login windows.
            drop(LAUNCHES.write().unwrap_or_else(|e| e.into_inner()));
            let items = windows(&app);
            if items.is_empty() {
                PHASE.store(APPROVED, Ordering::SeqCst);
                app.exit(0);
            } else {
                PHASE.store(REVIEW, Ordering::SeqCst);
                if let Some(win) = app.get_window("main") {
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
                let _ = app.emit_to("main", "app-exit-requested", items);
            }
        });
    }
    false
}

#[tauri::command]
pub async fn pending_app_exit(app: AppHandle) -> Result<Option<Vec<ExitWindow>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        (PHASE.load(Ordering::SeqCst) == REVIEW).then(|| windows(&app))
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_app_exit() {
    let _ = PHASE.compare_exchange(REVIEW, OPEN, Ordering::SeqCst, Ordering::SeqCst);
}

#[tauri::command]
pub async fn finish_app_exit(app: AppHandle) -> Result<Vec<ExitWindow>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if PHASE.load(Ordering::SeqCst) != REVIEW {
            return Err("退出请求已结束。".into());
        }
        let remaining = windows(&app);
        if remaining.is_empty() {
            PHASE
                .compare_exchange(REVIEW, APPROVED, Ordering::SeqCst, Ordering::SeqCst)
                .map_err(|_| "退出请求已结束。".to_owned())?;
            app.exit(0);
        }
        Ok(remaining)
    })
    .await
    .map_err(|e| e.to_string())?
}
