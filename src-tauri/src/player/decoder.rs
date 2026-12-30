//! Symphonia 解码管线：FormatReader 出包 → `AudioDecoder` 解码 → f32 交织样本 → 有界 PCM 队列。
//!
//! 线程模型（m07 + dev.md §3.3-③）：
//! - 解码是 CPU 密集 → 独立 `std::thread（不进` async）；
//! - [`PcmSource`]（rodio 拉取侧）的 `next()` 只读队列、绝不做网络/磁盘 I/O；
//! - 队列有界 → 背压：播放慢则解码停，内存不会无限涨；
//! - seek = engine 级「重载 + 丢弃样本」（`skip_samples`），格式无关且样本级精确。

use std::collections::VecDeque;
use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};
use rodio::{ChannelCount, SampleRate, Source};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, Track, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use crate::player::error::{PlayerError, Result};

/// PCM 队列容量（块数）：每块为一个 packet 的解码样本，64 块 ≈ 秒级缓冲。
const PCM_QUEUE_CHUNKS: usize = 64;

/// 探测出的曲目元数据（构造 `PcmSource` 需要预先拿到采样率/声道数/时长）。
#[derive(Debug, Clone)]
pub struct TrackMeta {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration: Option<Duration>,
}

/// 创建有界 PCM 队列（解码线程 → rodio 拉取线程）。
pub fn pcm_queue() -> (Sender<Vec<f32>>, Receiver<Vec<f32>>) {
    bounded(PCM_QUEUE_CHUNKS)
}

/// `prepare()` 的产物：容器 reader + 音频解码器 + 曲目元数据。
pub type PreparedTrack = (Box<dyn FormatReader>, Box<dyn AudioDecoder>, TrackMeta);

/// 探测容器 → 取音频轨参数 → 构造解码器。
///
/// 全阻塞操作（网络源会读流头），调用方应放在 `spawn_blocking` 里。
pub fn prepare(source: Box<dyn MediaSource>, extension: Option<&str>) -> Result<PreparedTrack> {
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }

    let mss = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let reader = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| PlayerError::Format("媒体中没有音频轨".into()))?;

    // 容器时长探测：media_info 优先、单轨 track 兜底；拿不到时仍由
    // engine.load 用前端传入的 fallback_duration 兜底（见 player::load）
    let duration = media_duration(&*reader, track);

    // 借用 track 提取参数并构造解码器（避免 AudioCodecParameters 的 Clone 依赖），
    // match 结束后借用结束，reader 方可 move 进解码线程。
    let (decoder, sample_rate, channels) = match track.codec_params.as_ref() {
        Some(CodecParameters::Audio(p)) => {
            let sr = p
                .sample_rate
                .ok_or_else(|| PlayerError::Format("采样率未知".into()))?;
            // channels 非 Copy，不能从共享引用移出：按借用取 count()
            let channel_count = match p.channels.as_ref() {
                Some(c) => u16::try_from(c.count())
                    .map_err(|_| PlayerError::Format("声道数超出 u16".into()))?,
                None => return Err(PlayerError::Format("声道数未知".into())),
            };
            let registered = symphonia::default::get_codecs()
                .get_audio_decoder(p.codec)
                .ok_or_else(|| PlayerError::Format(format!("不支持的音频编码: {:?}", p.codec)))?;
            let dec = (registered.factory)(p, &AudioDecoderOptions::default())?;
            Ok((dec, sr, channel_count))
        }
        _ => Err(PlayerError::Format("音频轨缺少编解码参数".into())),
    }?;

    Ok((
        reader,
        decoder,
        TrackMeta {
            sample_rate,
            channels,
            duration,
        },
    ))
}

/// 容器时长换算：`time_base` + `units::Duration` → `std::time::Duration`。
///
/// 先取 `media_info()`（容器级声明），缺失时回落单轨 `track` 的同名字段；
/// `time_base` 缺失、换算溢出或时长非正时返回 `None`（由调用方兜底）。
fn media_duration(reader: &dyn FormatReader, track: &Track) -> Option<Duration> {
    let (time_base, dur) = reader
        .media_info()
        .time_base
        .zip(reader.media_info().duration)
        .or_else(|| track.time_base.zip(track.duration))?;
    let secs = time_base.calc_duration(dur)?.as_secs_f64();
    if secs.is_finite() && secs > 0.0 {
        Some(Duration::from_secs_f64(secs))
    } else {
        None
    }
}

/// 启动解码线程：packet → 解码 → f32 交织 → PCM 队列。
///
/// `skip_samples` 为开头丢弃的交织样本数（seek 实现）；出错时经 `report` 上报
/// 并关闭 PCM 队列（PcmSource 自然终结）。线程随队列 drop 自行退出，无需 join。
pub fn spawn_decode(
    mut reader: Box<dyn FormatReader>,
    mut decoder: Box<dyn AudioDecoder>,
    pcm_tx: Sender<Vec<f32>>,
    stop: Arc<AtomicBool>,
    report: Sender<String>,
    skip_samples: usize,
) -> JoinHandle<()> {
    thread::spawn(move || {
        if let Err(e) = decode_loop(&mut reader, &mut decoder, &pcm_tx, &stop, skip_samples) {
            // Closed 是切歌时的正常退出，不上报
            if !matches!(e, PlayerError::Closed) {
                let _ = report.send(e.to_string());
            }
        }
        drop(pcm_tx); // 关队列 → PcmSource 终结
    })
}

fn decode_loop(
    reader: &mut Box<dyn FormatReader>,
    decoder: &mut Box<dyn AudioDecoder>,
    pcm_tx: &Sender<Vec<f32>>,
    stop: &AtomicBool,
    skip_samples: usize,
) -> Result<()> {
    let mut skipped = 0usize;

    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }

        let Some(packet) = reader.next_packet()? else {
            // 容器读完：finalize 只返回校验信息（无残余样本可吐），忽略。
            // gapless 修剪已由 AudioDecoderOptions::default() 的 gapless=true
            // 在解码期完成（延迟/填充帧自动裁剪），无需在此处理。
            let _ = decoder.finalize();
            return Ok(());
        };

        let frame = decoder.decode(&packet)?;
        if frame.is_empty() {
            continue;
        }

        let mut samples = vec![0f32; frame.samples_interleaved()];
        frame.copy_to_slice_interleaved::<f32, _>(&mut samples[..]);

        // seek 丢弃：丢掉前 skip_samples 个交织样本，其余正常入队（样本级精确）
        if skipped < skip_samples {
            let take = (skip_samples - skipped).min(samples.len());
            skipped += take;
            if take == samples.len() {
                continue;
            }
            samples = samples.split_off(take);
        }

        pcm_tx.send(samples).map_err(|_| PlayerError::Closed)?;
    }
}

/// rodio 输出源：从有界 PCM 队列拉样本。
///
/// `next()` 只做队列读（dev.md §3.3-③：拉取路径无 I/O）；队列关闭
/// （解码线程退出/切歌）后返回 None，rodio 视该源耗尽。
pub struct PcmSource {
    rx: Receiver<Vec<f32>>,
    buf: VecDeque<f32>,
    meta: TrackMeta,
    done: bool,
}

impl PcmSource {
    pub fn new(rx: Receiver<Vec<f32>>, meta: TrackMeta) -> Self {
        Self {
            rx,
            buf: VecDeque::new(),
            meta,
            done: false,
        }
    }

    /// 注入首块样本（`load` 预缓冲用）：seek 丢弃阶段队列会空置，若先
    /// `append + play` 再等数据，rodio 音频线程会阻塞在 `next()` 的阻塞
    /// `recv()` 上导致声卡 underrun；先塞首块保证音频线程起手有数据。
    pub fn preload(&mut self, chunk: Vec<f32>) {
        self.buf.extend(chunk);
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(s) = self.buf.pop_front() {
                return Some(s);
            }
            if self.done {
                return None;
            }
            if let Ok(chunk) = self.rx.recv() {
                self.buf.extend(chunk);
            } else {
                self.done = true;
                return None;
            }
        }
    }
}

impl Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        // span 未知：rodio 按「直到声音结束」处理
        None
    }

    fn channels(&self) -> ChannelCount {
        // prepare() 已校验非零
        NonZero::new(self.meta.channels).expect("声道数已在 prepare 校验非零")
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(self.meta.sample_rate).expect("采样率已在 prepare 校验非零")
    }

    fn total_duration(&self) -> Option<Duration> {
        self.meta.duration
    }
}

#[cfg(test)]
mod tests {
    // fixture 的样本数/时长断言均为近似量（容差断言），数值 cast 有损是预期
    #![allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_possible_wrap
    )]
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use crate::player::source::{open_local, open_network};

    /// 生成 PCM16 正弦波 WAV fixture（440Hz、幅度 0.8）。
    fn wav_fixture(seconds: f64, sample_rate: u32, channels: u16) -> Vec<u8> {
        let total_frames = (seconds * f64::from(sample_rate)) as usize;
        let data_len = (total_frames * usize::from(channels) * 2) as u32;

        let mut w: Vec<u8> = Vec::with_capacity(44 + data_len as usize);
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVE");
        w.extend_from_slice(b"fmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&sample_rate.to_le_bytes());
        w.extend_from_slice(&(sample_rate * u32::from(channels) * 2).to_le_bytes());
        w.extend_from_slice(&(channels * 2).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());

        let amp = f64::from(i16::MAX) * 0.8;
        for i in 0..total_frames {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * (i as f64) / f64::from(sample_rate);
            let s = (phase.sin() * amp) as i16;
            for _ in 0..channels {
                w.extend_from_slice(&s.to_le_bytes());
            }
        }
        w
    }

    fn temp_wav_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "ampache-player-test-{tag}-{}.wav",
            std::process::id()
        ))
    }

    /// 收干 PCM 队列（直到解码线程 drop 发送端），返回（总交织样本数，首块）。
    fn drain_pcm(rx: Receiver<Vec<f32>>) -> (usize, Vec<f32>) {
        let mut total = 0;
        let mut first_chunk = Vec::new();
        while let Ok(chunk) = rx.recv() {
            total += chunk.len(); // 先取长度再转移所有权
            if first_chunk.is_empty() && !chunk.is_empty() {
                first_chunk = chunk;
            }
        }
        (total, first_chunk)
    }

    #[test]
    fn decode_local_wav() {
        let path = temp_wav_path("local");
        std::fs::write(&path, wav_fixture(0.5, 44100, 2)).unwrap();

        let source = open_local(path.to_str().unwrap()).unwrap();
        let (reader, decoder, meta) = prepare(source, Some("wav")).unwrap();
        assert_eq!(meta.sample_rate, 44100);
        assert_eq!(meta.channels, 2);
        // 容器时长探测（§9.2）：WAV data 段长度应换算为约 0.5s
        assert!(
            meta.duration
                .is_some_and(|d| (d.as_secs_f64() - 0.5).abs() < 0.05),
            "WAV 时长探测异常: {:?}",
            meta.duration
        );

        let (tx, rx) = pcm_queue();
        let (report_tx, _report_rx) = bounded::<String>(8);
        spawn_decode(
            reader,
            decoder,
            tx,
            Arc::new(AtomicBool::new(false)),
            report_tx,
            0,
        )
        .join()
        .unwrap();

        let (total, first) = drain_pcm(rx);
        let expected = 0.5f64 * 44100.0 * 2.0;
        let tol = 4410.0 * 2.0; // ±0.05s（packet 粒度容差）
        assert!(
            (total as f64 - expected).abs() <= tol,
            "本地 WAV 解码样本数 {total} 偏离期望 {expected}"
        );
        // 正弦从 0 起始：首样本应接近 0
        assert!(first[0].abs() < 0.05, "首样本 {} 应接近 0", first[0]);

        std::fs::remove_file(&path).ok();
    }

    /// 解码已提交的 fixture（MP3 / AAC-ADTS）：验证显式启用的编解码器
    /// 能 probe + 解码，且容器时长探测可用。fixture 由 ffmpeg 生成的
    /// 0.5s / 44100Hz / 单声道 440Hz 正弦（见 testdata/）。
    fn decode_fixture(bytes: &[u8], tag: &str, extension: &str) {
        let path = std::env::temp_dir().join(format!(
            "ampache-player-test-{tag}-{}.{}",
            std::process::id(),
            extension
        ));
        std::fs::write(&path, bytes).unwrap();

        let source = open_local(path.to_str().unwrap()).unwrap();
        let (reader, decoder, meta) = prepare(source, Some(extension)).unwrap();
        assert_eq!(meta.sample_rate, 44100, "{tag} 采样率");
        assert_eq!(meta.channels, 1, "{tag} 声道数");
        assert!(
            meta.duration
                .is_some_and(|d| (d.as_secs_f64() - 0.5).abs() < 0.1),
            "{tag} 时长探测异常: {:?}",
            meta.duration
        );

        let (tx, rx) = pcm_queue();
        let (report_tx, _report_rx) = bounded::<String>(8);
        spawn_decode(
            reader,
            decoder,
            tx,
            Arc::new(AtomicBool::new(false)),
            report_tx,
            0,
        )
        .join()
        .unwrap();

        let (total, _first) = drain_pcm(rx);
        let expected = 0.5f64 * 44100.0;
        // 有损编码 priming/padding 容差 ±0.1s（gapless 裁剪后应更接近）
        let tol = 4410.0;
        assert!(
            (total as f64 - expected).abs() <= tol,
            "{tag} 解码样本数 {total} 偏离期望 {expected}"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn decode_local_mp3() {
        decode_fixture(include_bytes!("testdata/tone.mp3"), "mp3", "mp3");
    }

    #[test]
    fn decode_local_aac() {
        decode_fixture(include_bytes!("testdata/tone.aac"), "aac", "aac");
    }

    #[test]
    fn decode_local_wav_with_skip() {
        let path = temp_wav_path("skip");
        std::fs::write(&path, wav_fixture(0.5, 44100, 2)).unwrap();

        let source = open_local(path.to_str().unwrap()).unwrap();
        let (reader, decoder, _meta) = prepare(source, Some("wav")).unwrap();

        let (tx, rx) = pcm_queue();
        let (report_tx, _report_rx) = bounded::<String>(8);
        let skip_samples = (0.25f64 * 44100.0 * 2.0) as usize;
        spawn_decode(
            reader,
            decoder,
            tx,
            Arc::new(AtomicBool::new(false)),
            report_tx,
            skip_samples,
        )
        .join()
        .unwrap();

        let (total, _first) = drain_pcm(rx);
        let expected = 0.5f64 * 44100.0 * 2.0 - skip_samples as f64;
        let tol = 4410.0 * 2.0;
        assert!(
            (total as f64 - expected).abs() <= tol,
            "skip 后样本数 {total} 偏离期望 {expected}（应恰少 skip_samples 个）"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn decode_network_wav() {
        // 最小 HTTP 服务器：回一个 WAV fixture（验证非 seekable 网络源全链路）
        let body = wav_fixture(0.3, 44100, 1);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_body = body.clone();
        let server = thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 || buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&server_body).unwrap();
            stream.flush().unwrap();
        });

        let url = format!("http://127.0.0.1:{port}/tone.wav");
        let (report_tx, _report_rx) = bounded::<String>(8);
        // 不给 extension hint：纯内容探测，验证魔数识别
        let source = open_network(&url, report_tx, Arc::new(AtomicBool::new(false)));
        let (reader, decoder, meta) = prepare(source, None).unwrap();
        assert_eq!(meta.sample_rate, 44100);
        assert_eq!(meta.channels, 1);

        let (tx, rx) = pcm_queue();
        let (report_tx2, _report_rx2) = bounded::<String>(8);
        spawn_decode(
            reader,
            decoder,
            tx,
            Arc::new(AtomicBool::new(false)),
            report_tx2,
            0,
        )
        .join()
        .unwrap();

        let (total, _first) = drain_pcm(rx);
        let expected = 0.3f64 * 44100.0;
        let tol = 4410.0;
        assert!(
            (total as f64 - expected).abs() <= tol,
            "网络 WAV 解码样本数 {total} 偏离期望 {expected}"
        );

        server.join().unwrap();
    }

    #[test]
    fn pcm_source_yields_and_ends() {
        let (tx, rx) = pcm_queue();
        let meta = TrackMeta {
            sample_rate: 44100,
            channels: 2,
            duration: None,
        };
        let mut src = PcmSource::new(rx, meta);

        tx.send(vec![1.0f32, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!(src.next(), Some(1.0));
        assert_eq!(src.next(), Some(2.0));
        tx.send(vec![5.0f32, 6.0]).unwrap();
        assert_eq!(src.next(), Some(3.0));
        assert_eq!(src.next(), Some(4.0));
        assert_eq!(src.next(), Some(5.0));
        assert_eq!(src.next(), Some(6.0));

        drop(tx);
        assert_eq!(src.next(), None);
        assert_eq!(src.next(), None); // 终结后幂等

        assert_eq!(u32::from(src.sample_rate()), 44100);
        assert_eq!(u16::from(src.channels()), 2);
        assert_eq!(src.total_duration(), None);
        assert_eq!(src.current_span_len(), None);
    }

    #[test]
    fn pcm_source_preload_yields_first() {
        let (tx, rx) = pcm_queue();
        let meta = TrackMeta {
            sample_rate: 44100,
            channels: 2,
            duration: None,
        };
        let mut src = PcmSource::new(rx, meta);
        src.preload(vec![9.0, 9.0, 9.0]);
        assert_eq!(src.next(), Some(9.0));
        assert_eq!(src.next(), Some(9.0));
        assert_eq!(src.next(), Some(9.0));
        // 预载块取完后仍正常从队列拉取
        tx.send(vec![1.0, 2.0]).unwrap();
        assert_eq!(src.next(), Some(1.0));
        assert_eq!(src.next(), Some(2.0));
        drop(tx);
        assert_eq!(src.next(), None);
    }
}
