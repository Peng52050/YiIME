use super::*;
use crate::{Install, Item, Repo};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::BufRead;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use yiime_format::Kind;
use yiime_platform::DownloadMirror;

#[test]
#[ignore = "联网从词库仓库下一本几十 KB 的领域词库"]
fn downloads_and_installs_a_dictionary() {
    let dir = std::env::temp_dir().join("yima-dict-download-test");
    let _ = std::fs::remove_dir_all(&dir);
    let shared = Shared::new(None);
    let target = Target {
        item: Item::Dict("domain-automotive".to_owned()),
        repo: Repo::Dicts,
        tag: "domain-automotive-v1.0.0".to_owned(),
        install: Install::Qjz {
            dest: "dicts/domain-automotive.qj".to_owned(),
            kind: Kind::Dictionary,
        },
    };
    run(&target, &dir, &shared).unwrap();
    assert!(dir.join("dicts/domain-automotive.qj").is_file());
    let leftovers = std::fs::read_dir(dir.join("dicts"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".download-")
        })
        .count();
    assert_eq!(leftovers, 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn requires_exact_range_before_appending_a_partial_file() {
    let mut headers = reqwest::header::HeaderMap::new();
    assert!(!content_range_matches(&headers, 10, 25));
    for wrong in [
        "bytes 9-24/25",
        "bytes 10-23/25",
        "bytes 10-24/26",
        "bytes 10-24/*",
        "bytes 10-9/25",
    ] {
        headers.insert(reqwest::header::CONTENT_RANGE, wrong.parse().unwrap());
        assert!(!content_range_matches(&headers, 10, 25));
    }
    headers.insert(
        reqwest::header::CONTENT_RANGE,
        "bytes 10-24/25".parse().unwrap(),
    );
    assert!(content_range_matches(&headers, 10, 25));
}

#[test]
fn cancellation_does_not_wait_for_a_stalled_response() {
    let shared = Arc::new(Shared::new(None));
    let copy = Arc::clone(&shared);
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        copy.cancel.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let result = runtime().unwrap().block_on(cancellable(
        &shared,
        std::future::pending::<Result<(), DownloadError>>(),
    ));
    thread.join().unwrap();
    assert_eq!(result, Err(DownloadError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn hashes_as_lowercase_hex() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn reads_the_manifest_pack_sh_writes() {
    let text = r#"{
  "model": "zhiyi",
  "version": "1.0.0",
  "tag": "zhiyi-v1.0.0",
  "archive": {"bytes": 3, "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
  "parts": [
{"name": "zhiyi-v1.0.0.tar.gz.part1", "bytes": 2, "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},
{"name": "zhiyi-v1.0.0.tar.gz.part2", "bytes": 1, "sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}
  ]
}"#;
    let manifest = check_manifest(text.as_bytes(), "zhiyi-v1.0.0").unwrap();
    assert_eq!(manifest.archive.bytes, 3);
    assert_eq!(manifest.parts[1].name, "zhiyi-v1.0.0.tar.gz.part2");
    assert!(check_manifest(text.as_bytes(), "zhiyi-v2.0.0").is_err());
}

/// `parts` 个分块、每块 `bytes` 字节的清单，整包尺寸按加起来写。
fn manifest_with_parts(parts: usize, bytes: u64) -> String {
    let names: Vec<String> = (0..parts)
        .map(|index| {
            format!(r#"{{"name": "x.part{index}", "bytes": {bytes}, "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}"#)
        })
        .collect();
    format!(
        r#"{{"tag": "x-v1", "archive": {{"bytes": {}, "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}, "parts": [{}]}}"#,
        bytes.saturating_mul(parts as u64),
        names.join(", ")
    )
}

#[test]
fn rejects_part_sizes_the_downloader_cannot_hold() {
    // 单个分块超过上限：先于任何分配被拒
    let text = manifest_with_parts(1, MAX_PART_BYTES + 1);
    assert!(matches!(
        check_manifest(text.as_bytes(), "x-v1"),
        Err(DownloadError::BadManifest(_))
    ));

    // 0 字节的分块
    let text = manifest_with_parts(1, 0);
    assert!(matches!(
        check_manifest(text.as_bytes(), "x-v1"),
        Err(DownloadError::BadManifest(_))
    ));

    // 每块都合法，加起来超过整包上限
    let over_archive_parts = (MAX_ARCHIVE_BYTES / MAX_PART_BYTES + 1) as usize;
    let text = manifest_with_parts(over_archive_parts, MAX_PART_BYTES);
    assert!(matches!(
        check_manifest(text.as_bytes(), "x-v1"),
        Err(DownloadError::BadManifest(_))
    ));

    // 尺寸对得上就放行
    let text = manifest_with_parts(2, 1024);
    assert!(check_manifest(text.as_bytes(), "x-v1").is_ok());

    // 模型仓库 pack.sh 按 95 MB 切块的实际分片尺寸（如 zhiyi-flash / zhiyi-pumpkin）必须放行
    let text = r#"{
  "model": "zhiyi/pumpkin",
  "version": "2026-12-02",
  "tag": "zhiyi-pumpkin-2026-12-02",
  "archive": {"bytes": 203813436, "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
  "parts": [
{"name": "zhiyi-pumpkin-2026-12-02.tar.gz.part1", "bytes": 95000000, "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},
{"name": "zhiyi-pumpkin-2026-12-02.tar.gz.part2", "bytes": 95000000, "sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"},
{"name": "zhiyi-pumpkin-2026-12-02.tar.gz.part3", "bytes": 13813436, "sha256": "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}
  ]
}"#;
    let manifest = check_manifest(text.as_bytes(), "zhiyi-pumpkin-2026-12-02").unwrap();
    assert_eq!(manifest.archive.bytes, 203_813_436);
    assert_eq!(manifest.parts.len(), 3);
}

#[test]
fn parts_must_add_up_to_the_archive() {
    let text = r#"{
  "tag": "x-v1",
  "archive": {"bytes": 3, "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
  "parts": [
{"name": "x.part1", "bytes": 2, "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},
{"name": "x.part2", "bytes": 2, "sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}
  ]
}"#;
    assert_eq!(
        check_manifest(text.as_bytes(), "x-v1").unwrap_err(),
        DownloadError::ManifestSize
    );
}

fn make_test_targz(dir_name: &str, file_name: &str, content: &[u8]) -> Vec<u8> {
    let mut gz = Vec::new();
    let encoder = GzEncoder::new(&mut gz, Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_size(content.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, format!("{dir_name}/{file_name}"), content)
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap();
    gz
}

fn parse_http_request(stream: &mut std::net::TcpStream) -> (String, Option<u64>) {
    let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut range_start = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap_or(0);
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("range")
            && let Some(start) = v
                .trim()
                .strip_prefix("bytes=")
                .and_then(|s| s.split('-').next())
        {
            range_start = start.trim().parse::<u64>().ok();
        }
    }
    (path, range_start)
}

#[test]
fn strict_model_auth_never_follows_redirection_or_falls_back_to_unsigned() {
    let source = TcpListener::bind("127.0.0.1:0").unwrap();
    let source_addr = source.local_addr().unwrap();
    let foreign = TcpListener::bind("127.0.0.1:0").unwrap();
    let foreign_addr = foreign.local_addr().unwrap();
    foreign.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = source.accept().unwrap();
        let (path, _) = parse_http_request(&mut stream);
        assert_eq!(path, "/demo-v1/release-auth.json");
        write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: http://{foreign_addr}/payload\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
    });
    let root = std::env::temp_dir().join(format!("yima-signed-origin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let installed = root.join("models/demo");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(installed.join("weights.bin"), b"previous").unwrap();
    let target = Target {
        item: Item::Model("demo".into()),
        repo: Repo::Models,
        tag: "demo-v1".into(),
        install: Install::Archive {
            archive_dir: "demo".into(),
            install_dir: "models/demo".into(),
        },
    };
    let cfg = DownloadConfig {
        mirror: DownloadMirror::Custom,
        custom_mirror_url: format!("http://{source_addr}"),
        proxy: "none".into(),
        require_signed_models: true,
        ..DownloadConfig::default()
    };
    let error = run_with(&target, &root, &Shared::new(None), &cfg).unwrap_err();
    assert_eq!(error, DownloadError::Status(302));
    server.join().unwrap();
    assert_eq!(
        foreign.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(
        std::fs::read(installed.join("weights.bin")).unwrap(),
        b"previous"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn streaming_range_resume_and_sha256_verification() {
    let payload = vec![b'A'; 180 * 1024]; // 180 KB > 64 KB buffer
    let archive = make_test_targz("demo", "weights.bin", &payload);
    let split = archive.len() / 2;
    let part1 = &archive[..split];
    let part2 = &archive[split..];
    let tag = "demo-v1.0.0";
    let manifest_json = format!(
        r#"{{
  "tag": "{tag}",
  "archive": {{"bytes": {}, "sha256": "{}"}},
  "parts": [
{{"name": "p1.bin", "bytes": {}, "sha256": "{}"}},
{{"name": "p2.bin", "bytes": {}, "sha256": "{}"}}
  ]
}}"#,
        archive.len(),
        sha256(&archive),
        part1.len(),
        sha256(part1),
        part2.len(),
        sha256(part2),
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let p1_hits = Arc::new(AtomicUsize::new(0));
    let p2_range_hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let p1_hits_srv = Arc::clone(&p1_hits);
    let p2_range_hits_srv = Arc::clone(&p2_range_hits);
    let stop_srv = Arc::clone(&stop);
    let manifest_srv = manifest_json.clone();
    let part1_srv = part1.to_vec();
    let part2_srv = part2.to_vec();

    let server = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop_srv.load(Ordering::Relaxed) {
                break;
            }
            let Ok(mut stream) = stream else { break };
            let (path, range) = parse_http_request(&mut stream);
            if path.ends_with("/manifest.json") {
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    manifest_srv.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.write_all(manifest_srv.as_bytes());
            } else if path.ends_with("/p1.bin") {
                let hit = p1_hits_srv.fetch_add(1, Ordering::Relaxed);
                if hit == 0 {
                    // 首次请求宣告 Accept-Ranges: bytes，但只吐一半就断开
                    let half = part1_srv.len() / 2;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        part1_srv.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(&part1_srv[..half]);
                } else {
                    let start = range.unwrap_or(0) as usize;
                    let slice = &part1_srv[start..];
                    let resp = if start > 0 {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            start,
                            part1_srv.len() - 1,
                            part1_srv.len()
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            slice.len()
                        )
                    };
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(slice);
                }
            } else if path.ends_with("/p2.bin") {
                // 测试预置 `.part` 文件断点续传：必须收到 Range 并返回 206
                let start = range.unwrap_or(0) as usize;
                if start > 0 {
                    p2_range_hits_srv.fetch_add(1, Ordering::Relaxed);
                }
                let slice = &part2_srv[start..];
                let resp = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        start,
                        part2_srv.len() - 1,
                        part2_srv.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.write_all(slice);
            }
        }
    });

    let root = std::env::temp_dir().join(format!("yima-stream-resume-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let target = Target {
        item: Item::Model("demo".to_owned()),
        repo: Repo::Models,
        tag: tag.to_owned(),
        install: Install::Archive {
            archive_dir: "demo".to_owned(),
            install_dir: "models/demo".to_owned(),
        },
    };
    let work = target.work_dir(&root).join(sha256(&archive));
    std::fs::create_dir_all(&work).unwrap();
    // 预先在磁盘写入 p2.bin 的前 10 字节 `.part`，验证跨次启动的 Range 续传
    let pre_len = part2.len().min(10);
    std::fs::write(work.join("part-p2.bin.part"), &part2[..pre_len]).unwrap();

    let cfg = DownloadConfig {
        mirror: DownloadMirror::Custom,
        custom_mirror_url: format!("http://{addr}"),
        proxy: "none".to_owned(),
        resume_enabled: true,
        require_signed_models: false,
        max_retries: 2,
        connect_timeout_sec: 5,
        read_timeout_sec: 5,
    };
    let shared = Shared::new(None);
    run_with(&target, &root, &shared, &cfg).unwrap();

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(addr);
    let _ = server.join();
    assert_eq!(p1_hits.load(Ordering::Relaxed), 2);
    assert_eq!(p2_range_hits.load(Ordering::Relaxed), 1);
    assert_eq!(
        std::fs::read(root.join("models/demo/weights.bin")).unwrap(),
        payload
    );
    assert!(!work.exists(), "work dir must be cleaned after install");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn checksum_mismatch_removes_partial_and_rejects_rename() {
    let part_bytes = b"corrupted-payload";
    let expected_sha = sha256(b"real-payload-same");
    assert_eq!(part_bytes.len(), b"real-payload-same".len());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let tag = "bad-v1.0.0";
    let manifest_json = format!(
        r#"{{"tag": "{tag}", "archive": {{"bytes": {}, "sha256": "{expected_sha}"}}, "parts": [{{"name": "p1.bin", "bytes": {}, "sha256": "{expected_sha}"}}]}}"#,
        part_bytes.len(),
        part_bytes.len(),
    );
    let server = std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let Ok(mut stream) = stream else { break };
            let (path, _) = parse_http_request(&mut stream);
            let body = if path.ends_with("/manifest.json") {
                manifest_json.as_bytes()
            } else {
                part_bytes.as_slice()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
        }
    });

    let root = std::env::temp_dir().join(format!("yima-bad-sha-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let target = Target {
        item: Item::Dict("bad".to_owned()),
        repo: Repo::Dicts,
        tag: tag.to_owned(),
        install: Install::Qjz {
            dest: "dicts/bad.qj".to_owned(),
            kind: Kind::Dictionary,
        },
    };
    let cfg = DownloadConfig {
        mirror: DownloadMirror::Custom,
        custom_mirror_url: format!("http://{addr}"),
        proxy: "none".to_owned(),
        resume_enabled: true,
        require_signed_models: false,
        max_retries: 0,
        connect_timeout_sec: 5,
        read_timeout_sec: 5,
    };
    let shared = Shared::new(None);
    let err = run_with(&target, &root, &shared, &cfg).unwrap_err();
    let _ = server.join();
    assert_eq!(
        err,
        DownloadError::BadChecksum {
            name: "p1.bin".to_owned()
        }
    );
    let work = target.work_dir(&root).join(&expected_sha);
    assert!(!work.join("part-p1.bin.part").exists());
    assert!(!work.join("part-p1.bin").exists());
    let _ = std::fs::remove_dir_all(&root);
}
