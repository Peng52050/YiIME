use super::*;

#[test]
fn asset_versions_support_semver_and_dated_models() {
    for (file, expected) in [
        ("base-phrases-v1.0.1.yiz", Some("1.0.1")),
        ("zhiyi-feather-2026-11-27.zip", Some("2026-11-27")),
        (
            "msime-reranker-4m-abcd-v2026-12-20.safetensors",
            Some("2026-12-20"),
        ),
        ("msime-reranker-4m-sentence-model.safetensors", None),
        ("bad-2026-aa-23.zip", None),
        ("词.zip", None),
    ] {
        assert_eq!(version_from_filename(file), expected, "{file}");
    }
}
use flate2::Compression;
use flate2::write::GzEncoder;

fn qjz(dest: &str) -> Install {
    Install::Qjz {
        dest: dest.to_owned(),
        kind: Kind::Dictionary,
    }
}

#[test]
fn direct_file_unpacks_yiz_and_verifies_sha256() {
    let dir = std::env::temp_dir().join(format!("yima-direct-yiz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("medicine.yi");
    yiime_format::Writer::new(Kind::Dictionary, &yiime_format::Metadata::default())
        .unwrap()
        .section(*b"TEXT", "医学".as_bytes())
        .write_to(&raw)
        .unwrap();
    let yiz = dir.join("medicine.yiz");
    qjz::compress(&raw, &yiz).unwrap();
    let digest = crate::fetch::hex(&Sha256::digest(std::fs::read(&yiz).unwrap()));

    let dl = dir.join("downloads");
    let ok_install = Install::DirectFile {
        dest: "dicts/medicine.yi".to_owned(),
        kind: Kind::Dictionary,
        file: "medicine.yiz".to_owned(),
        sha256: Some(digest),
        fallback_urls: Vec::new(),
    };
    ok_install.run(&yiz, &dir.join("work"), &dl, "v1").unwrap();
    let installed = std::fs::read(dl.join("dicts/medicine.yi")).unwrap();
    assert_eq!(&installed[..8], &yiime_format::MAGIC);

    let bad_install = Install::DirectFile {
        dest: "dicts/medicine-bad.yi".to_owned(),
        kind: Kind::Dictionary,
        file: "medicine.yiz".to_owned(),
        sha256: Some("0".repeat(64)),
        fallback_urls: Vec::new(),
    };
    assert!(matches!(
        bad_install.run(&yiz, &dir.join("work"), &dl, "v1"),
        Err(DownloadError::BadChecksum { .. })
    ));
    assert!(!dl.join("dicts/medicine-bad.yi").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_plain_relative_paths_are_installed() {
    assert!(qjz("dicts/domain-medicine.qj").check().is_ok());
    assert!(qjz("glossaries/glossary-ja.qj").check().is_ok());
    for bad in [
        "dicts/../../evil.qj",
        "../evil.qj",
        "/etc/passwd",
        "dicts//x.qj",
        "C:/Windows/evil.qj",
    ] {
        assert!(qjz(bad).check().is_err(), "{bad} should be rejected");
    }
}

#[test]
fn model_archive_directory_is_checked_too() {
    let good = Install::Archive {
        archive_dir: "zhiyi-onnx".to_owned(),
        install_dir: "models/zhiyi-onnx".to_owned(),
    };
    assert!(good.check().is_ok());
    let escapes = [
        Install::Archive {
            archive_dir: "../../..".to_owned(),
            install_dir: "models/zhiyi-onnx".to_owned(),
        },
        Install::Archive {
            archive_dir: "zhiyi-onnx".to_owned(),
            install_dir: "../../Documents".to_owned(),
        },
    ];
    for install in escapes {
        assert!(install.check().is_err());
    }
}

fn make_archive(path: &Path, dir: &str, file: &str, content: &[u8]) {
    let out = File::create(path).unwrap();
    let encoder = GzEncoder::new(out, Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_size(content.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, format!("{dir}/{file}"), content)
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap();
}

#[test]
fn interrupted_rename_restores_old_model_before_a_failed_replacement() {
    let root = std::env::temp_dir().join(format!("yima-interrupted-swap-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let target = root.join("model");
    let previous = backup_path(&target).unwrap();
    std::fs::create_dir_all(&previous).unwrap();
    std::fs::write(previous.join("model.qjm"), b"old stable").unwrap();
    let missing_staged_model = root.join("missing-new-model");
    assert!(replace_dir(&missing_staged_model, &root, &target).is_err());
    assert_eq!(
        std::fs::read(target.join("model.qjm")).unwrap(),
        b"old stable"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn archive_install_writes_and_updates_release_tag() {
    let root = std::env::temp_dir().join(format!(
        "yiime-download-install-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let downloads = root.join("downloads");
    let work1 = root.join("work1");
    let work2 = root.join("work2");
    std::fs::create_dir_all(&work1).unwrap();
    std::fs::create_dir_all(&work2).unwrap();

    let archive1 = work1.join("v1.tar.gz");
    make_archive(&archive1, "hanzhang/tongbian", "model.qjm", b"v1-weights");
    let install = Install::Archive {
        archive_dir: "hanzhang/tongbian".to_owned(),
        install_dir: "models/hanzhang-tongbian".to_owned(),
    };
    install
        .run(&archive1, &work1, &downloads, "hanzhang-tongbian-v1.0.0")
        .unwrap();

    let installed = downloads.join("models/hanzhang-tongbian");
    assert_eq!(
        std::fs::read_to_string(installed.join(RELEASE_TAG_FILE)).unwrap(),
        "hanzhang-tongbian-v1.0.0"
    );
    assert_eq!(
        std::fs::read(installed.join("model.qjm")).unwrap(),
        b"v1-weights"
    );

    let archive2 = work2.join("v2.tar.gz");
    make_archive(&archive2, "hanzhang/tongbian", "model.qjm", b"v2-weights");
    install
        .run(
            &archive2,
            &work2,
            &downloads,
            "hanzhang-tongbian-2026-11-20",
        )
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(installed.join(RELEASE_TAG_FILE)).unwrap(),
        "hanzhang-tongbian-2026-11-20"
    );
    assert_eq!(
        std::fs::read(installed.join("model.qjm")).unwrap(),
        b"v2-weights"
    );

    let _ = std::fs::remove_dir_all(&root);
}

fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for &(name, content) in files {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn write_test_qjm(path: &Path, kind: Kind) {
    yiime_format::Writer::new(kind, &yiime_format::Metadata::default())
        .unwrap()
        .section(*b"CONF", b"{}")
        .write_to(path)
        .unwrap();
}

#[test]
fn staged_proof_moves_with_weights_and_bad_digest_leaves_previous_model() {
    let root = std::env::temp_dir().join(format!("yima-staged-proof-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let target = root.join("models/demo");
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("weights.bin"), b"old").unwrap();
    let archive = work.join("candidate.tar.gz");
    make_archive(&archive, "demo", "weights.bin", b"new");
    let record = b"already verified proof bytes".to_vec();
    assert_eq!(
        unpack_archive(
            &archive,
            "demo",
            &work,
            &target,
            "demo-v2",
            Some(&("a".repeat(64), record.clone()))
        ),
        Err(DownloadError::BadArchive),
    );
    assert_eq!(std::fs::read(target.join("weights.bin")).unwrap(), b"old");
    assert!(!target.join(PROOF_FILE).exists());

    let digest = crate::fetch::hex(&Sha256::digest(std::fs::read(&archive).unwrap()));
    unpack_archive(
        &archive,
        "demo",
        &work,
        &target,
        "demo-v2",
        Some(&(digest, record.clone())),
    )
    .unwrap();
    assert_eq!(std::fs::read(target.join("weights.bin")).unwrap(), b"new");
    assert_eq!(std::fs::read(target.join(PROOF_FILE)).unwrap(), record);
    assert_eq!(
        std::fs::read(backup_path(&target).unwrap().join("weights.bin")).unwrap(),
        b"old"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn offline_cannot_replace_an_install_with_a_proof_record_or_supply_its_own() {
    let root = std::env::temp_dir().join(format!("yima-offline-proof-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let model = root.join("models/demo");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::write(model.join("model.safetensors"), b"old").unwrap();
    std::fs::write(model.join(PROOF_FILE), b"unreadable proof fails closed").unwrap();
    let offline = root.join("demo.zip");
    std::fs::write(&offline, build_zip(&[("model.safetensors", b"new")])).unwrap();
    assert!(matches!(
        import_offline_model(&offline, &root, Some("demo")),
        Err(DownloadError::BadManifest(_))
    ));
    assert_eq!(
        std::fs::read(model.join("model.safetensors")).unwrap(),
        b"old"
    );

    let fake = PROOF_FILE.to_ascii_uppercase();
    let offline = root.join("inject-proof.zip");
    std::fs::write(
        &offline,
        build_zip(&[("model.safetensors", b"new"), (&fake, b"reserved")]),
    )
    .unwrap();
    assert!(matches!(
        import_offline_model(&offline, &root, Some("another")),
        Err(DownloadError::BadManifest(_))
    ));
    assert!(!root.join("models/another").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn offline_import_supports_zip_dir_qjm_and_targz() {
    let root = std::env::temp_dir().join(format!(
        "yiime-download-offline-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let downloads = root.join("downloads");

    // 1. .zip with nested zhiyi/flash/ layout + macOS metadata
    let flash_zip = root.join("some-package.zip");
    std::fs::write(
        &flash_zip,
        build_zip(&[
            ("zhiyi/flash/model.safetensors", b"weights-v1"),
            ("zhiyi/flash/tokenizer.json", b"{}"),
            ("__MACOSX/zhiyi/flash/._model.safetensors", b"junk"),
        ]),
    )
    .unwrap();
    let res = import_offline_model(&flash_zip, &downloads, None).unwrap();
    assert_eq!(res.model_id, "zhiyi-flash");
    assert_eq!(
        std::fs::read(downloads.join("models/zhiyi-flash/model.safetensors")).unwrap(),
        b"weights-v1"
    );
    assert_eq!(
        std::fs::read_to_string(downloads.join("models/zhiyi-flash").join(RELEASE_TAG_FILE))
            .unwrap(),
        "offline"
    );

    // 2. .zip flat layout inferring id from filename, replacing existing
    let flash_zip2 = root.join("zhiyi-flash-2026-12-01.zip");
    std::fs::write(
        &flash_zip2,
        build_zip(&[("model.safetensors", b"weights-v2")]),
    )
    .unwrap();
    let res2 = import_offline_model(&flash_zip2, &downloads, None).unwrap();
    assert_eq!(res2.model_id, "zhiyi-flash");
    assert_eq!(
        std::fs::read(downloads.join("models/zhiyi-flash/model.safetensors")).unwrap(),
        b"weights-v2"
    );
    assert!(!downloads.join("models/zhiyi-flash/tokenizer.json").exists());

    // 3. unpacked directory
    let pumpkin_dir = root.join("zhiyi-pumpkin");
    std::fs::create_dir_all(&pumpkin_dir).unwrap();
    std::fs::write(pumpkin_dir.join("model.safetensors"), b"pumpkin-weights").unwrap();
    let res3 = import_offline_model(&pumpkin_dir, &downloads, None).unwrap();
    assert_eq!(res3.model_id, "zhiyi-pumpkin");
    assert_eq!(
        std::fs::read(downloads.join("models/zhiyi-pumpkin/model.safetensors")).unwrap(),
        b"pumpkin-weights"
    );

    // 4. .qjm file (validated as Kind::Model)
    let qjm_path = root.join("hanzhang-tongbian.qjm");
    write_test_qjm(&qjm_path, Kind::Model);
    let res4 = import_offline_model(&qjm_path, &downloads, None).unwrap();
    assert_eq!(res4.model_id, "hanzhang-tongbian");
    assert!(
        downloads
            .join("models/hanzhang-tongbian/hanzhang-tongbian.qjm")
            .is_file()
    );

    let ymm_path = root.join("hanzhang-tongbian.yim");
    write_test_qjm(&ymm_path, Kind::Model);
    let res4_new = import_offline_model(&ymm_path, &downloads, None).unwrap();
    assert_eq!(res4_new.model_id, "hanzhang-tongbian");
    assert!(res4_new.install_dir.join("hanzhang-tongbian.yim").is_file());
    assert!(qjm_path.is_file());
    assert!(ymm_path.is_file());

    // 5. .tar.gz archive reusing Install::run
    let tar_path = root.join("zhiyi-feather-2026-11-27.tar.gz");
    make_archive(
        &tar_path,
        "zhiyi/feather",
        "model.safetensors",
        b"feather-weights",
    );
    let res5 = import_offline_model(&tar_path, &downloads, None).unwrap();
    assert_eq!(res5.model_id, "zhiyi-feather");
    assert_eq!(
        std::fs::read(downloads.join("models/zhiyi-feather/model.safetensors")).unwrap(),
        b"feather-weights"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn offline_import_rejects_traversal_bad_qjm_and_invalid_packages() {
    let root = std::env::temp_dir().join(format!(
        "yiime-download-offline-reject-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let downloads = root.join("downloads");

    // Zip with path traversal
    let bad_zip = root.join("zhiyi-flash.zip");
    std::fs::write(
        &bad_zip,
        build_zip(&[("../evil.txt", b"bad"), ("model.safetensors", b"weights")]),
    )
    .unwrap();
    assert!(import_offline_model(&bad_zip, &downloads, None).is_err());
    assert!(!root.join("evil.txt").exists());

    // Zip without model markers
    let empty_zip = root.join("zhiyi-flash-empty.zip");
    std::fs::write(&empty_zip, build_zip(&[("README.md", b"hi")])).unwrap();
    assert!(matches!(
        import_offline_model(&empty_zip, &downloads, None),
        Err(DownloadError::NoArchiveDir)
    ));

    // Wrong kind .qjm (Dictionary instead of Model)
    let bad_qjm = root.join("dict.qjm");
    write_test_qjm(&bad_qjm, Kind::Dictionary);
    assert!(import_offline_model(&bad_qjm, &downloads, None).is_err());

    // Unsafe target_id
    let ok_qjm = root.join("model.qjm");
    write_test_qjm(&ok_qjm, Kind::Model);
    assert!(import_offline_model(&ok_qjm, &downloads, Some("../escape")).is_err());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn import_offline_model_dispatches_non_model_stored_zip_packages() {
    let root = std::env::temp_dir().join(format!("yima-offline-dispatch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let pkg = root.join("yima-offline-reverse-component-v1.zip");
    let name = b"component.yirev";
    let data = b"rev-data";
    let mut stored = Vec::new();
    stored.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    stored.extend_from_slice(&20u16.to_le_bytes());
    stored.extend_from_slice(&0u16.to_le_bytes());
    stored.extend_from_slice(&0u16.to_le_bytes());
    stored.extend_from_slice(&[0u8; 8]);
    stored.extend_from_slice(&(data.len() as u32).to_le_bytes());
    stored.extend_from_slice(&(data.len() as u32).to_le_bytes());
    stored.extend_from_slice(&(name.len() as u16).to_le_bytes());
    stored.extend_from_slice(&0u16.to_le_bytes());
    stored.extend_from_slice(name);
    stored.extend_from_slice(data);
    std::fs::write(&pkg, stored).unwrap();
    let downloads = root.join("downloads");
    let installed = import_offline_model(&pkg, &downloads, None).unwrap();
    assert_eq!(installed.model_id, "offline-reverse");
    assert_eq!(
        std::fs::read(downloads.join("reverse/component.yirev")).unwrap(),
        b"rev-data"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn direct_file_zip_installs_zhiyi_and_tongbian_models_cleanly() {
    let root = std::env::temp_dir().join(format!("yima-direct-model-zip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let downloads = root.join("downloads");
    let work = root.join("work");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(&work).unwrap();

    // 1. zhiyi-feather ZIP (safetensors)
    let zhiyi_zip = work.join("zhiyi-feather-v1.0.0.zip");
    let zhiyi_bytes = build_zip(&[
        ("zhiyi-feather/model.safetensors", b"weights" as &[u8]),
        ("zhiyi-feather/config.json", b"{}" as &[u8]),
        ("zhiyi-feather/tokenizer.json", b"{}" as &[u8]),
    ]);
    std::fs::write(&zhiyi_zip, &zhiyi_bytes).unwrap();
    let zhiyi_sha = crate::fetch::hex(&Sha256::digest(&zhiyi_bytes));
    let missing_sha = Install::DirectFile {
        dest: "models/zhiyi-feather".to_owned(),
        kind: Kind::Model,
        file: "zhiyi-feather-v1.0.0.zip".to_owned(),
        sha256: None,
        fallback_urls: Vec::new(),
    };
    assert!(matches!(
        missing_sha.run(&zhiyi_zip, &work.join("w0"), &downloads, "assets-models-v1"),
        Err(DownloadError::BadChecksum { .. })
    ));
    let zhiyi_install = Install::DirectFile {
        dest: "models/zhiyi-feather".to_owned(),
        kind: Kind::Model,
        file: "zhiyi-feather-v1.0.0.zip".to_owned(),
        sha256: Some(zhiyi_sha),
        fallback_urls: Vec::new(),
    };
    zhiyi_install
        .run(&zhiyi_zip, &work.join("w1"), &downloads, "assets-models-v1")
        .unwrap();
    assert!(
        downloads
            .join("models/zhiyi-feather/model.safetensors")
            .is_file()
    );
    assert!(
        downloads
            .join("models/zhiyi-feather/.release-meta")
            .is_file()
    );
    assert!(
        downloads
            .join("models/zhiyi-feather/.release-tag")
            .is_file()
    );

    // 2. hanzhang-tongbian ZIP (.qjm)
    let qjm_file = work.join("tongbian.qjm");
    write_test_qjm(&qjm_file, Kind::Model);
    let qjm_bytes = std::fs::read(&qjm_file).unwrap();
    let tb_zip = work.join("hanzhang-tongbian-2026-11-20.zip");
    let tb_bytes = build_zip(&[("hanzhang-tongbian/tongbian.qjm", qjm_bytes.as_slice())]);
    std::fs::write(&tb_zip, &tb_bytes).unwrap();
    let tb_sha = crate::fetch::hex(&Sha256::digest(&tb_bytes));
    let tb_install = Install::DirectFile {
        dest: "models/hanzhang-tongbian".to_owned(),
        kind: Kind::Model,
        file: "hanzhang-tongbian-2026-11-20.zip".to_owned(),
        sha256: Some(tb_sha),
        fallback_urls: Vec::new(),
    };
    tb_install
        .run(&tb_zip, &work.join("w2"), &downloads, "assets-models-v1")
        .unwrap();
    assert!(
        downloads
            .join("models/hanzhang-tongbian/tongbian.qjm")
            .is_file()
    );
    assert!(
        downloads
            .join("models/hanzhang-tongbian/.release-meta")
            .is_file()
    );
    assert!(
        downloads
            .join("models/hanzhang-tongbian/.release-tag")
            .is_file()
    );

    let _ = std::fs::remove_dir_all(&root);
}
