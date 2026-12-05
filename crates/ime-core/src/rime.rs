//! librime 绑定。
//!
//! 采用**运行时加载**（libloading + `rime_get_api`），而不是编译期链接：
//! - 构建不需要 librime 头文件和 .dylib/.so，CI 和没装 librime 的机器也能编译、跑其余测试；
//! - macOS 上 app 自带 librime（`Contents/Frameworks/librime.1.dylib`，官方 release），不依赖鼠须管 / Homebrew；
//! - 结构体布局按 librime 1.x 的 `rime_api.h` 手写（已对照 1.16.0）。
//!
//! librime 的全局状态（setup/initialize）每个进程只能有一份，所以由 [`RimeRuntime`] 单例持有；
//! 每个 [`RimeEngine`] 对应一个 Rime session。

#![allow(non_camel_case_types)]

use crate::engine::{Candidate, Engine, EngineStatus, Menu, Preedit, Snapshot};
use crate::key::KeyEvent;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

type Bool = c_int;
type RimeSessionId = usize;

#[repr(C)]
struct RimeTraits {
    data_size: c_int,
    shared_data_dir: *const c_char,
    user_data_dir: *const c_char,
    distribution_name: *const c_char,
    distribution_code_name: *const c_char,
    distribution_version: *const c_char,
    app_name: *const c_char,
    modules: *const *const c_char,
    min_log_level: c_int,
    log_dir: *const c_char,
    prebuilt_data_dir: *const c_char,
    staging_dir: *const c_char,
}

#[repr(C)]
struct RimeComposition {
    length: c_int,
    cursor_pos: c_int,
    sel_start: c_int,
    sel_end: c_int,
    preedit: *mut c_char,
}

#[repr(C)]
struct RimeCandidate {
    text: *mut c_char,
    comment: *mut c_char,
    reserved: *mut c_void,
}

#[repr(C)]
struct RimeMenu {
    page_size: c_int,
    page_no: c_int,
    is_last_page: Bool,
    highlighted_candidate_index: c_int,
    num_candidates: c_int,
    candidates: *mut RimeCandidate,
    select_keys: *mut c_char,
}

#[repr(C)]
struct RimeCommit {
    data_size: c_int,
    text: *mut c_char,
}

#[repr(C)]
struct RimeContext {
    data_size: c_int,
    composition: RimeComposition,
    menu: RimeMenu,
    commit_text_preview: *mut c_char,
    select_labels: *mut *mut c_char,
}

#[repr(C)]
struct RimeStatus {
    data_size: c_int,
    schema_id: *mut c_char,
    schema_name: *mut c_char,
    is_disabled: Bool,
    is_composing: Bool,
    is_ascii_mode: Bool,
    is_full_shape: Bool,
    is_simplified: Bool,
    is_traditional: Bool,
    is_ascii_punct: Bool,
}

#[repr(C)]
struct RimeSchemaListItem {
    schema_id: *mut c_char,
    name: *mut c_char,
    reserved: *mut c_void,
}

#[repr(C)]
struct RimeSchemaList {
    size: usize,
    list: *mut RimeSchemaListItem,
}

type NotificationHandler =
    unsafe extern "C" fn(*mut c_void, RimeSessionId, *const c_char, *const c_char);

/// `RimeApi` 的前缀部分（我们只用到 select_schema 为止的字段；通过指针访问，不需要完整大小）。
#[repr(C)]
struct RimeApi {
    data_size: c_int,
    setup: Option<unsafe extern "C" fn(*mut RimeTraits)>,
    set_notification_handler:
        Option<unsafe extern "C" fn(Option<NotificationHandler>, *mut c_void)>,
    initialize: Option<unsafe extern "C" fn(*mut RimeTraits)>,
    finalize: Option<unsafe extern "C" fn()>,
    start_maintenance: Option<unsafe extern "C" fn(Bool) -> Bool>,
    is_maintenance_mode: Option<unsafe extern "C" fn() -> Bool>,
    join_maintenance_thread: Option<unsafe extern "C" fn()>,
    deployer_initialize: Option<unsafe extern "C" fn(*mut RimeTraits)>,
    prebuild: Option<unsafe extern "C" fn() -> Bool>,
    deploy: Option<unsafe extern "C" fn() -> Bool>,
    deploy_schema: Option<unsafe extern "C" fn(*const c_char) -> Bool>,
    deploy_config_file: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> Bool>,
    sync_user_data: Option<unsafe extern "C" fn() -> Bool>,
    create_session: Option<unsafe extern "C" fn() -> RimeSessionId>,
    find_session: Option<unsafe extern "C" fn(RimeSessionId) -> Bool>,
    destroy_session: Option<unsafe extern "C" fn(RimeSessionId) -> Bool>,
    cleanup_stale_sessions: Option<unsafe extern "C" fn()>,
    cleanup_all_sessions: Option<unsafe extern "C" fn()>,
    process_key: Option<unsafe extern "C" fn(RimeSessionId, c_int, c_int) -> Bool>,
    commit_composition: Option<unsafe extern "C" fn(RimeSessionId) -> Bool>,
    clear_composition: Option<unsafe extern "C" fn(RimeSessionId)>,
    get_commit: Option<unsafe extern "C" fn(RimeSessionId, *mut RimeCommit) -> Bool>,
    free_commit: Option<unsafe extern "C" fn(*mut RimeCommit) -> Bool>,
    get_context: Option<unsafe extern "C" fn(RimeSessionId, *mut RimeContext) -> Bool>,
    free_context: Option<unsafe extern "C" fn(*mut RimeContext) -> Bool>,
    get_status: Option<unsafe extern "C" fn(RimeSessionId, *mut RimeStatus) -> Bool>,
    free_status: Option<unsafe extern "C" fn(*mut RimeStatus) -> Bool>,
    set_option: Option<unsafe extern "C" fn(RimeSessionId, *const c_char, Bool)>,
    get_option: Option<unsafe extern "C" fn(RimeSessionId, *const c_char) -> Bool>,
    set_property: Option<unsafe extern "C" fn(RimeSessionId, *const c_char, *const c_char)>,
    get_property:
        Option<unsafe extern "C" fn(RimeSessionId, *const c_char, *mut c_char, usize) -> Bool>,
    get_schema_list: Option<unsafe extern "C" fn(*mut RimeSchemaList) -> Bool>,
    free_schema_list: Option<unsafe extern "C" fn(*mut RimeSchemaList)>,
    get_current_schema: Option<unsafe extern "C" fn(RimeSessionId, *mut c_char, usize) -> Bool>,
    select_schema: Option<unsafe extern "C" fn(RimeSessionId, *const c_char) -> Bool>,
    /// schema_open … select_candidate（对照 rime_api.h 1.18.0，共 37 个函数指针），我们不用，只占位以对齐 `get_version`。
    _unused: [*const c_void; 37],
    get_version: Option<unsafe extern "C" fn() -> *const c_char>,
}

/// `RIME_STRUCT_INIT`：data_size = sizeof(T) - sizeof(int)。
fn rime_struct<T>() -> T {
    // SAFETY: 这些都是只含整数和裸指针的 repr(C) 结构体，全零是合法值。
    let mut v: T = unsafe { std::mem::zeroed() };
    let size = (std::mem::size_of::<T>() - std::mem::size_of::<c_int>()) as c_int;
    // SAFETY: 所有使用 rime_struct 的类型第一个字段都是 `data_size: c_int`。
    unsafe { *(&mut v as *mut T as *mut c_int) = size };
    v
}

unsafe fn cstr(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

#[derive(Debug)]
pub enum RimeError {
    LibraryNotFound(Vec<PathBuf>),
    Load(String),
    MissingFunction(&'static str),
    Deploy,
    Session,
    AlreadyInitialized,
}

impl std::fmt::Display for RimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RimeError::LibraryNotFound(tried) => {
                write!(f, "librime not found (tried {tried:?}); set SOUP_RIME_LIB")
            }
            RimeError::Load(e) => write!(f, "failed to load librime: {e}"),
            RimeError::MissingFunction(n) => write!(f, "librime api lacks {n}"),
            RimeError::Deploy => write!(f, "rime deployment failed"),
            RimeError::Session => write!(f, "failed to create rime session"),
            RimeError::AlreadyInitialized => {
                write!(f, "rime runtime already initialized with different options")
            }
        }
    }
}

impl std::error::Error for RimeError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RimeOptions {
    pub library: Option<PathBuf>,
    pub shared_data_dir: PathBuf,
    pub user_data_dir: PathBuf,
    /// librime 日志目录；None = 只写 stderr。
    pub log_dir: Option<PathBuf>,
    pub app_name: String,
    pub distribution_name: String,
    pub distribution_code_name: String,
    pub distribution_version: String,
    /// 启动时做完整检查并部署（首次运行或配置变化时需要）。
    pub full_check: bool,
    pub min_log_level: i32,
}

impl RimeOptions {
    pub fn new(shared_data_dir: impl Into<PathBuf>, user_data_dir: impl Into<PathBuf>) -> Self {
        Self {
            library: None,
            shared_data_dir: shared_data_dir.into(),
            user_data_dir: user_data_dir.into(),
            log_dir: None,
            app_name: "rime.soup-ime".into(),
            distribution_name: "Soup IME".into(),
            distribution_code_name: "soup-ime".into(),
            distribution_version: env!("CARGO_PKG_VERSION").into(),
            full_check: true,
            min_log_level: 2,
        }
    }

    /// 平台默认数据目录。用户目录**不**默认复用鼠须管/小狼毫的目录：
    /// 两个前端同时打开同一个 userdb 会抢 LevelDB 锁。是否复用由用户显式配置。
    pub fn platform_default() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        if cfg!(target_os = "macos") {
            // soup-ime 自带 default.yaml、方案和词典，全部安装在用户目录里；共享目录就指向用户目录，
            // 不再读取鼠须管 / rime-prelude 的任何数据
            let user = home.join("Library/Application Support/SoupIME/rime");
            let mut o = Self::new(user.clone(), user);
            o.log_dir = Some(home.join("Library/Logs/SoupIME"));
            o
        } else if cfg!(windows) {
            let appdata = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_default();
            let user = appdata.join("SoupIME\\rime");
            Self::new(user.clone(), user)
        } else {
            let data = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"));
            let user = data.join("soup-ime/rime");
            Self::new(user.clone(), user)
        }
    }

    pub fn from_config(cfg: &crate::config::RimePaths) -> Self {
        let mut o = Self::platform_default();
        if let Some(p) = &cfg.user_data_dir {
            o.user_data_dir = p.clone();
            o.shared_data_dir = p.clone();
        }
        if let Some(p) = &cfg.shared_data_dir {
            o.shared_data_dir = p.clone();
        }
        if let Some(p) = &cfg.log_dir {
            o.log_dir = Some(p.clone());
        }
        o.library = cfg.library.clone();
        o
    }
}

/// 把共享配置同步到 Rime 用户目录：`src/*.yaml`，以及 `src/data/*/*.yaml`（bundle 里放词典数据的位置）。
/// 返回实际写入的文件数。
///
/// 覆盖规则（**个人定制永远安全**）：
/// - 以 `.custom.yaml` 结尾的文件是用户的补丁文件：目标已存在就**绝不改动**，不存在才创建一份桩文件；
/// - 其余文件（`soup_*.yaml`、方案、词典）是 soup-ime 受管文件：内容不同才覆盖，相同则不重写（保留 mtime，避免触发重新部署）。
pub fn install_shared_config(src: &Path, user_dir: &Path) -> std::io::Result<usize> {
    let mut written = install_yaml_dir(src, user_dir)?;
    if let Ok(rd) = std::fs::read_dir(src.join("data")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            written += install_yaml_dir(&d, user_dir)?;
        }
    }
    Ok(written)
}

/// 仓库布局版本：`root/rime/*.yaml` 加 `root/data/*/*.yaml`。规则同 [`install_shared_config`]。
pub fn install_repo_config(root: &Path, user_dir: &Path) -> std::io::Result<usize> {
    let mut written = install_yaml_dir(&root.join("rime"), user_dir)?;
    if let Ok(rd) = std::fs::read_dir(root.join("data")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            written += install_yaml_dir(&d, user_dir)?;
        }
    }
    Ok(written)
}

/// 同步单个目录下的 `*.yaml`（不递归），规则同 [`install_shared_config`]。
pub fn install_yaml_dir(dir: &Path, user_dir: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(user_dir)?;
    let mut written = 0;
    for e in std::fs::read_dir(dir)?.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".yaml") {
            continue;
        }
        let dst = user_dir.join(name);
        if name.ends_with(".custom.yaml") {
            if dst.exists() {
                continue; // 用户的补丁文件，永不覆盖
            }
            std::fs::copy(&p, &dst)?;
            written += 1;
            continue;
        }
        let new = std::fs::read(&p)?;
        if std::fs::read(&dst).ok().as_deref() != Some(new.as_slice()) {
            std::fs::write(&dst, new)?;
            written += 1;
        }
    }
    Ok(written)
}

/// 开发用：仓库里 `scripts/fetch-librime-macos.sh` 下载的 librime（`platform/macos/vendor/librime/lib/librime.1.dylib`），存在才返回。
/// `soup-cli` 和测试用它；正式的 app 用打包在 `Contents/Frameworks` 里的那份。
pub fn repo_vendor_library(repo_root: &Path) -> Option<PathBuf> {
    let p = repo_root.join("platform/macos/vendor/librime/lib/librime.1.dylib");
    p.exists().then_some(p)
}

/// 按优先级返回 librime 候选路径：`SOUP_RIME_LIB` 环境变量（开发覆盖）→ 随 app 打包的那份 → 系统默认（仅 Linux / Windows）。
/// macOS 上**不再**查找鼠须管或 Homebrew 的 librime：soup-ime 自带一份，与它们互不依赖。
pub fn default_library_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("SOUP_RIME_LIB") {
        v.push(PathBuf::from(p));
    }
    if cfg!(target_os = "macos") {
        // SoupIME.app/Contents/MacOS/SoupIME → ../Frameworks/librime.1.dylib
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
        {
            v.push(dir.join("../Frameworks/librime.1.dylib"));
            v.push(dir.join("librime.1.dylib"));
        }
    } else if cfg!(windows) {
        v.push("rime.dll".into());
    } else {
        v.push("librime.so.1".into());
        v.push("librime.so".into());
    }
    v
}

pub struct RimeRuntime {
    _lib: libloading::Library,
    library_path: PathBuf,
    version: String,
    api: *mut RimeApi,
    options: RimeOptions,
    /// librime 的会话 API 本身是线程安全的，但我们把对它的调用串行化，避免平台壳误用。
    lock: Mutex<()>,
}

// SAFETY: api 指针指向 librime 内部的静态表，进程生命周期内有效；调用经 `lock` 串行化。
unsafe impl Send for RimeRuntime {}
unsafe impl Sync for RimeRuntime {}

static RUNTIME: OnceLock<Result<Arc<RimeRuntime>, String>> = OnceLock::new();

macro_rules! api_fn {
    ($api:expr, $name:ident) => {
        (*$api)
            .$name
            .ok_or(RimeError::MissingFunction(stringify!($name)))?
    };
}

impl RimeRuntime {
    /// 初始化（每进程一次）。再次调用时若选项相同则返回同一个实例。
    pub fn init(options: RimeOptions) -> Result<Arc<RimeRuntime>, RimeError> {
        let res = RUNTIME.get_or_init(|| {
            Self::init_inner(options.clone())
                .map(Arc::new)
                .map_err(|e| e.to_string())
        });
        match res {
            Ok(rt) if rt.options == options => Ok(rt.clone()),
            Ok(_) => Err(RimeError::AlreadyInitialized),
            Err(e) => Err(RimeError::Load(e.clone())),
        }
    }

    pub fn options(&self) -> &RimeOptions {
        &self.options
    }

    /// 实际加载的 librime 动态库路径（规范化后）。
    pub fn library_path(&self) -> &Path {
        &self.library_path
    }

    /// librime 自报的版本号（`RimeApi::get_version`），如 "1.18.0"。
    pub fn version(&self) -> &str {
        &self.version
    }

    /// 一行描述，写日志用：`librime 1.18.0 from /path/to/librime.1.dylib`。
    pub fn describe(&self) -> String {
        format!(
            "librime {} from {}",
            self.version,
            self.library_path.display()
        )
    }

    /// 已经初始化过的运行时（没有则 None）。
    pub fn current() -> Option<Arc<RimeRuntime>> {
        RUNTIME.get().and_then(|r| r.as_ref().ok().cloned())
    }

    fn load_library(explicit: Option<&Path>) -> Result<(libloading::Library, PathBuf), RimeError> {
        let candidates: Vec<PathBuf> = match explicit {
            Some(p) => vec![p.to_path_buf()],
            None => default_library_candidates(),
        };
        let mut last_err = None;
        for c in &candidates {
            // 绝对路径不存在时直接跳过；裸文件名交给动态链接器搜索。
            if c.is_absolute() && !c.exists() {
                continue;
            }
            // SAFETY: 加载 librime；其初始化代码只做静态注册。
            match unsafe { libloading::Library::new(c) } {
                Ok(lib) => {
                    return Ok((lib, std::fs::canonicalize(c).unwrap_or_else(|_| c.clone())))
                }
                Err(e) => last_err = Some(format!("{}: {e}", c.display())),
            }
        }
        Err(match last_err {
            Some(e) => RimeError::Load(e),
            None => RimeError::LibraryNotFound(candidates),
        })
    }

    fn init_inner(options: RimeOptions) -> Result<RimeRuntime, RimeError> {
        let (lib, library_path) = Self::load_library(options.library.as_deref())?;
        // SAFETY: rime_get_api 的签名为 `RimeApi* rime_get_api(void)`。
        let api = unsafe {
            let get: libloading::Symbol<unsafe extern "C" fn() -> *mut RimeApi> = lib
                .get(b"rime_get_api\0")
                .map_err(|e| RimeError::Load(e.to_string()))?;
            get()
        };
        if api.is_null() {
            return Err(RimeError::Load("rime_get_api returned null".into()));
        }
        std::fs::create_dir_all(&options.user_data_dir)
            .map_err(|e| RimeError::Load(e.to_string()))?;
        if let Some(d) = &options.log_dir {
            std::fs::create_dir_all(d).map_err(|e| RimeError::Load(e.to_string()))?;
        }

        let c = |s: &str| CString::new(s).expect("nul in path");
        let p = |p: &Path| c(&p.to_string_lossy());
        let shared = p(&options.shared_data_dir);
        let user = p(&options.user_data_dir);
        let dist = c(&options.distribution_name);
        let code = c(&options.distribution_code_name);
        let ver = c(&options.distribution_version);
        let app = c(&options.app_name);
        let log = options.log_dir.as_deref().map(p).unwrap_or_else(|| c(""));

        let mut traits: RimeTraits = rime_struct();
        traits.shared_data_dir = shared.as_ptr();
        traits.user_data_dir = user.as_ptr();
        traits.distribution_name = dist.as_ptr();
        traits.distribution_code_name = code.as_ptr();
        traits.distribution_version = ver.as_ptr();
        traits.app_name = app.as_ptr();
        traits.min_log_level = options.min_log_level;
        traits.log_dir = log.as_ptr();

        // SAFETY: traits 及其指向的字符串在调用期间有效；librime 会自行复制。
        unsafe {
            let setup = api_fn!(api, setup);
            let initialize = api_fn!(api, initialize);
            let start_maintenance = api_fn!(api, start_maintenance);
            let join = api_fn!(api, join_maintenance_thread);
            setup(&mut traits);
            initialize(&mut traits);
            if start_maintenance(options.full_check as Bool) != 0 {
                join();
            }
        }
        // SAFETY: get_version 返回 librime 内部的静态字符串。
        let version = unsafe { (*api).get_version.map(|f| f()).and_then(|p| cstr(p)) }
            .unwrap_or_else(|| "unknown".into());
        Ok(RimeRuntime {
            _lib: lib,
            library_path,
            version,
            api,
            options,
            lock: Mutex::new(()),
        })
    }

    pub fn schemas(&self) -> Vec<(String, String)> {
        let _g = self.lock.lock().unwrap();
        let mut out = Vec::new();
        // SAFETY: 标准 get/free 配对。
        unsafe {
            let (Some(get), Some(free)) =
                ((*self.api).get_schema_list, (*self.api).free_schema_list)
            else {
                return out;
            };
            let mut list = RimeSchemaList {
                size: 0,
                list: std::ptr::null_mut(),
            };
            if get(&mut list) != 0 {
                for i in 0..list.size {
                    let item = &*list.list.add(i);
                    out.push((
                        cstr(item.schema_id).unwrap_or_default(),
                        cstr(item.name).unwrap_or_default(),
                    ));
                }
                free(&mut list);
            }
        }
        out
    }
}

pub struct RimeEngine {
    rt: Arc<RimeRuntime>,
    session: RimeSessionId,
}

impl RimeEngine {
    pub fn new(rt: Arc<RimeRuntime>) -> Result<Self, RimeError> {
        // SAFETY: create_session 无参数。
        let session = unsafe {
            let _g = rt.lock.lock().unwrap();
            api_fn!(rt.api, create_session)()
        };
        if session == 0 {
            return Err(RimeError::Session);
        }
        Ok(Self { rt, session })
    }

    /// 便捷构造：初始化运行时（若尚未）并新建会话。
    pub fn open(options: RimeOptions) -> Result<Self, RimeError> {
        Self::new(RimeRuntime::init(options)?)
    }

    pub fn runtime(&self) -> &Arc<RimeRuntime> {
        &self.rt
    }

    pub fn set_option(&mut self, option: &str, value: bool) {
        let o = CString::new(option).unwrap();
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 有效，字符串在调用期间有效。
        unsafe {
            if let Some(f) = (*self.rt.api).set_option {
                f(self.session, o.as_ptr(), value as Bool)
            }
        }
    }

    pub fn get_option(&self, option: &str) -> bool {
        let o = CString::new(option).unwrap();
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: 同上。
        unsafe {
            (*self.rt.api)
                .get_option
                .map(|f| f(self.session, o.as_ptr()) != 0)
                .unwrap_or(false)
        }
    }

    /// 在已持有锁的情况下读取 commit/context/status。
    unsafe fn read_state(&self, handled: bool) -> Snapshot {
        let api = &*self.rt.api;
        let mut snap = Snapshot {
            handled,
            ..Default::default()
        };

        if let (Some(get), Some(free)) = (api.get_commit, api.free_commit) {
            let mut commit: RimeCommit = rime_struct();
            if get(self.session, &mut commit) != 0 {
                snap.commit = cstr(commit.text);
                free(&mut commit);
            }
        }

        if let (Some(get), Some(free)) = (api.get_context, api.free_context) {
            let mut ctx: RimeContext = rime_struct();
            if get(self.session, &mut ctx) != 0 {
                let comp = &ctx.composition;
                if comp.length > 0 {
                    if let Some(text) = cstr(comp.preedit) {
                        let clamp = |v: c_int| (v.max(0) as usize).min(text.len());
                        snap.preedit = Some(Preedit {
                            cursor: clamp(comp.cursor_pos),
                            sel_start: clamp(comp.sel_start),
                            sel_end: clamp(comp.sel_end),
                            text,
                        });
                    }
                }
                let m = &ctx.menu;
                let n = m.num_candidates.max(0) as usize;
                let mut menu = Menu {
                    highlighted: m.highlighted_candidate_index.max(0) as usize,
                    page_no: m.page_no.max(0) as usize,
                    is_last_page: m.is_last_page != 0,
                    ..Default::default()
                };
                let select_keys: Vec<char> = cstr(m.select_keys)
                    .map(|s| s.chars().collect())
                    .unwrap_or_default();
                for i in 0..n {
                    let c = &*m.candidates.add(i);
                    menu.candidates.push(Candidate {
                        text: cstr(c.text).unwrap_or_default(),
                        comment: cstr(c.comment).filter(|s| !s.is_empty()),
                    });
                    let label = if !ctx.select_labels.is_null() {
                        cstr(*ctx.select_labels.add(i))
                    } else {
                        select_keys.get(i).map(|k| k.to_string())
                    };
                    menu.labels
                        .push(label.unwrap_or_else(|| ((i + 1) % 10).to_string()));
                }
                snap.menu = menu;
                free(&mut ctx);
            }
        }

        snap.status = self.read_status();
        snap
    }

    unsafe fn read_status(&self) -> EngineStatus {
        let api = &*self.rt.api;
        let mut st = EngineStatus::default();
        if let (Some(get), Some(free)) = (api.get_status, api.free_status) {
            let mut s: RimeStatus = rime_struct();
            if get(self.session, &mut s) != 0 {
                st.schema_id = cstr(s.schema_id).unwrap_or_default();
                st.schema_name = cstr(s.schema_name).unwrap_or_default();
                st.ascii_mode = s.is_ascii_mode != 0;
                st.composing = s.is_composing != 0;
                free(&mut s);
            }
        }
        st
    }
}

impl Engine for RimeEngine {
    fn process_key(&mut self, key: KeyEvent) -> Snapshot {
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 有效。
        unsafe {
            let handled = match (*self.rt.api).process_key {
                Some(f) => f(self.session, key.keysym as c_int, key.modifiers.0 as c_int) != 0,
                None => false,
            };
            self.read_state(handled)
        }
    }

    fn reset(&mut self) {
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 有效。
        unsafe {
            if let Some(f) = (*self.rt.api).clear_composition {
                f(self.session)
            }
        }
    }

    fn select_schema(&mut self, schema_id: &str) -> bool {
        let id = CString::new(schema_id).unwrap();
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 有效。
        unsafe {
            (*self.rt.api)
                .select_schema
                .map(|f| f(self.session, id.as_ptr()) != 0)
                .unwrap_or(false)
        }
    }

    fn schemas(&self) -> Vec<(String, String)> {
        self.rt.schemas()
    }

    fn status(&self) -> EngineStatus {
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 有效。
        unsafe { self.read_status() }
    }
}

impl Drop for RimeEngine {
    fn drop(&mut self) {
        let _g = self.rt.lock.lock().unwrap();
        // SAFETY: session 由本对象创建且只销毁一次。
        unsafe {
            if let Some(f) = (*self.rt.api).destroy_session {
                f(self.session);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_never_overwrites_custom_yaml() {
        let base = std::env::temp_dir().join(format!("soup-install-test-{}", std::process::id()));
        let (src, user) = (base.join("src"), base.join("user"));
        std::fs::create_dir_all(src.join("data/ja")).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(src.join("soup_a.yaml"), "managed v1").unwrap();
        std::fs::write(src.join("default.custom.yaml"), "stub").unwrap();
        std::fs::write(src.join("other.custom.yaml"), "stub").unwrap();
        std::fs::write(src.join("data/ja/dict.yaml"), "dict v1").unwrap();
        std::fs::write(user.join("default.custom.yaml"), "MY EDITS").unwrap();

        // 首次：受管文件 + 缺失的桩文件被写入，已存在的个人补丁不动
        assert_eq!(install_shared_config(&src, &user).unwrap(), 3);
        assert_eq!(
            std::fs::read_to_string(user.join("default.custom.yaml")).unwrap(),
            "MY EDITS"
        );
        assert_eq!(
            std::fs::read_to_string(user.join("other.custom.yaml")).unwrap(),
            "stub"
        );
        assert_eq!(
            std::fs::read_to_string(user.join("dict.yaml")).unwrap(),
            "dict v1"
        );

        // 用户改了桩文件、上游受管文件更新：只有受管文件被覆盖
        std::fs::write(user.join("other.custom.yaml"), "edited").unwrap();
        std::fs::write(src.join("other.custom.yaml"), "stub v2").unwrap();
        std::fs::write(src.join("soup_a.yaml"), "managed v2").unwrap();
        assert_eq!(install_shared_config(&src, &user).unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(user.join("other.custom.yaml")).unwrap(),
            "edited"
        );
        assert_eq!(
            std::fs::read_to_string(user.join("soup_a.yaml")).unwrap(),
            "managed v2"
        );
        // 再跑一次：无变化
        assert_eq!(install_shared_config(&src, &user).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn library_candidates_never_point_at_squirrel_or_homebrew() {
        for c in default_library_candidates() {
            let s = c.to_string_lossy();
            assert!(
                !s.contains("Squirrel")
                    && !s.contains("/opt/homebrew")
                    && !s.contains("/usr/local/lib"),
                "{s}"
            );
        }
    }

    #[test]
    fn struct_init_sizes() {
        let c: RimeContext = rime_struct();
        assert_eq!(c.data_size as usize, std::mem::size_of::<RimeContext>() - 4);
        let s: RimeStatus = rime_struct();
        assert_eq!(s.data_size as usize, std::mem::size_of::<RimeStatus>() - 4);
        // 64 位平台上的布局与 C 一致（对照 rime_api.h 1.16.0）
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(std::mem::size_of::<RimeTraits>(), 96);
            assert_eq!(std::mem::size_of::<RimeContext>(), 88);
            assert_eq!(std::mem::size_of::<RimeStatus>(), 56);
        }
    }
}
