//! 控制面：`$XDG_RUNTIME_DIR/soup-ime.sock` 上的行协议，**不在按键热路径上**。
//! 给 dux 状态栏插件之类读状态、切方案、看延迟用。
//!
//!   status            → schema_id<TAB>schema_name<TAB>ascii|native
//!   schemas           → 每行 schema_id<TAB>name
//!   schema <id>       → ok | error
//!   candidates        → page<TAB>页码<TAB>last|more，然后每行 标签<TAB>候选
//!   latency           → 延迟统计
//!   quit              → 退出守护进程

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("soup-ime.sock")
}

pub fn bind() -> std::io::Result<UnixListener> {
    let path = socket_path();
    if path.exists() {
        // 若已有实例在监听则拒绝启动，否则清理残留文件。
        if UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                "another soup-ime-wayland is running",
            ));
        }
        std::fs::remove_file(&path)?;
    }
    let l = UnixListener::bind(&path)?;
    l.set_nonblocking(true)?;
    Ok(l)
}

/// 读一行命令，交给 `handle` 生成回复。
pub fn serve_one(stream: UnixStream, handle: impl FnOnce(&str) -> String) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let reply = handle(line.trim());
    (&stream).write_all(reply.as_bytes())?;
    if !reply.ends_with('\n') {
        (&stream).write_all(b"\n")?;
    }
    Ok(())
}
