//! 曲目字节源：本地文件与网络流（边下边播）。
//!
//! 线程模型（m07 + dev.md §3.3）：
//! - 下载是独立 `std::thread：reqwest` blocking + `copy_to` 写入有界字节队列
//!   （I/O 密集但单流，专用线程比 async 桥接更简单可靠）；
//! - 解码线程经 [`NetworkMediaSource`] 的阻塞 `Read` 取字节；
//! - 网络源 `is_seekable() = false`，symphonia 自动跳过依赖 seek 的探测
//!   （如 trailing metadata，见 `Probe::probe` 的 `mss.is_seekable()` 分支）；
//! - 中止级联：engine 置 stop 标志 → `read` 至多 200ms 内返回 EOF → 解码线程退出
//!   → 字节队列接收端 drop → 下载线程 send 失败退出。无死锁、无残留线程。

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded};
use symphonia::core::io::MediaSource;

use crate::player::error::Result;

/// `字节队列容量：copy_to` 按块写入，512 块 ≈ 数 MB ≈ 十几秒 lookahead（WAV 1536kbps 约 10s）。
const BYTE_QUEUE_CHUNKS: usize = 512;

/// 网络读超时轮询间隔：stop 标志经此生效，保证切歌时 200ms 内级联退出。
const RECV_TIMEOUT: Duration = Duration::from_millis(200);

/// 网络连接超时（秒）。
const CONNECT_TIMEOUT_SECS: u64 = 10;

/// 进程级共享的 blocking 客户端（连接池复用；每曲新建会丢连接池）。
/// 只收紧连接超时：blocking 客户端没有单次读超时，整体 `timeout` 会按
/// 总时长截断长曲目，故不用；stall 保护靠 stop 标志级联中止（切歌时
/// 网络源 200ms 内 EOF，下载线程 send 失败退出）。
/// 构建失败则存 `None`，`download` 报错而非惊慌。
static DOWNLOAD_CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();

fn download_client() -> Option<&'static reqwest::blocking::Client> {
    DOWNLOAD_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
                .build()
                .ok()
        })
        .as_ref()
}

/// 打开本地文件为媒体源（支持裸路径与 `file://` URL）。
///
/// symphonia-core 已为 `std::fs::File` 实现 `MediaSource`（`is_seekable` 按元数据判定）。
pub fn open_local(path: &str) -> Result<Box<dyn MediaSource>> {
    let path = path.strip_prefix("file://").unwrap_or(path);
    Ok(Box::new(File::open(path)?))
}

/// 打开网络流并启动下载线程（边下边播：解码侧消费时才拉取，背压经有界队列传导）。
///
/// `stop` 与解码线程共享同一标志：engine 置位后 `read` 至多 200ms 返回 EOF，
/// 解码线程退出并 drop 字节队列接收端，下载线程 send 失败随之退出（级联中止）。
/// `report` 用于把下载错误上报给 engine 监控线程（`player://error` 事件）。
pub fn open_network(
    url: &str,
    report: Sender<String>,
    stop: Arc<AtomicBool>,
) -> Box<dyn MediaSource> {
    let (tx, rx) = bounded::<Vec<u8>>(BYTE_QUEUE_CHUNKS);
    let url = url.to_string();
    thread::spawn(move || {
        if let Err(e) = download(&url, tx) {
            let _ = report.send(format!("下载失败: {e}"));
        }
        // tx 随线程结束 drop → 解码侧 recv 得到 Disconnected → 正常收尾
    });

    Box::new(NetworkMediaSource {
        rx,
        buf: VecDeque::new(),
        eof: false,
        stop,
    })
}

fn download(url: &str, tx: Sender<Vec<u8>>) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let client = download_client().ok_or("下载客户端构建失败")?;
    let mut resp = client.get(url).send()?.error_for_status()?;
    let mut writer = QueueWriter { tx };
    resp.copy_to(&mut writer)?;
    Ok(())
}

/// 把 `copy_to` 的写入转投字节队列；接收端 drop 后 send 失败 → `copy_to` 中止 → 线程退出。
struct QueueWriter {
    tx: Sender<Vec<u8>>,
}

impl Write for QueueWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tx
            .send(buf.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "消费端已退出"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// 网络流媒体源：`Read` 阻塞在字节队列上；`Seek` 恒报错（`is_seekable() = false`，
/// symphonia 据此跳过一切 seek 依赖）。
pub struct NetworkMediaSource {
    rx: Receiver<Vec<u8>>,
    buf: VecDeque<u8>,
    eof: bool,
    stop: Arc<AtomicBool>,
}

impl Read for NetworkMediaSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            if !self.buf.is_empty() {
                let n = out.len().min(self.buf.len());
                for (slot, byte) in out.iter_mut().zip(self.buf.drain(..n)) {
                    *slot = byte;
                }
                return Ok(n);
            }
            if self.eof || self.stop.load(Ordering::Relaxed) {
                self.eof = true;
                return Ok(0);
            }
            match self.rx.recv_timeout(RECV_TIMEOUT) {
                Ok(chunk) => {
                    if !chunk.is_empty() {
                        self.buf.extend(chunk);
                    }
                }
                // 超时：回头检查 stop 标志（切歌/停止的中止通道），循环继续
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.eof = true;
                    return Ok(0);
                }
            }
        }
    }
}

impl Seek for NetworkMediaSource {
    fn seek(&mut self, _pos: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "网络流不可 seek",
        ))
    }
}

impl MediaSource for NetworkMediaSource {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// mock HTTP 服务器：一次连接读请求头后回 `body`，再按 `hold` 决定是否挂住。
    fn spawn_server(body: Vec<u8>, hold: Duration) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 || buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
            if !hold.is_zero() {
                thread::sleep(hold); // 模拟慢服务器：不关连接，读侧应靠 stop 标志退出
            }
        });
        port
    }

    fn dummy_report() -> (Sender<String>, Receiver<String>) {
        bounded::<String>(8)
    }

    #[test]
    fn network_source_reads_full_body() {
        let body: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
        let port = spawn_server(body.clone(), Duration::ZERO);
        let (report_tx, _report_rx) = dummy_report();
        let mut src = open_network(
            &format!("http://127.0.0.1:{port}/blob.bin"),
            report_tx,
            Arc::new(AtomicBool::new(false)),
        );
        let mut got = Vec::new();
        src.read_to_end(&mut got).unwrap();
        assert_eq!(got, body);
        assert!(!src.is_seekable());
        assert_eq!(src.byte_len(), None);
        assert!(src.seek(SeekFrom::Start(0)).is_err());
    }

    #[test]
    fn network_source_stop_returns_eof_promptly() {
        // 滴流服务器：先发 1024 字节就挂住（剩余字节迟迟不来），
        // 读侧 buffer 耗尽后置 stop，下一读应在约 200ms 内 EOF
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 || buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&vec![7u8; 1024]);
            let _ = stream.flush();
            thread::sleep(Duration::from_secs(10)); // 剩余字节迟到：stop 必须先行生效
        });
        let (report_tx, _report_rx) = dummy_report();
        let stop = Arc::new(AtomicBool::new(false));
        let mut src = open_network(
            &format!("http://127.0.0.1:{port}/slow.bin"),
            report_tx,
            Arc::clone(&stop),
        );
        let mut buf = [0u8; 1024];
        assert_eq!(src.read(&mut buf).unwrap(), 1024);
        stop.store(true, Ordering::Relaxed);
        let start = std::time::Instant::now();
        assert_eq!(src.read(&mut buf).unwrap(), 0);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "stop 后 EOF 过慢: {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn download_client_is_shared() {
        let a = download_client().expect("下载客户端应构建成功");
        let b = download_client().expect("下载客户端应构建成功");
        assert!(std::ptr::eq(a, b), "应复用同一进程级客户端实例");
    }
}
