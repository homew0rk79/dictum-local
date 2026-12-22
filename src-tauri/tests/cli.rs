use std::{fs, process::Command};

#[tokio::test]
async fn transcribe_ignores_legacy_http_provider_and_requires_a_local_model() {
    let directory = std::env::temp_dir().join(format!("dictum-cli-test-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&directory).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let config = serde_json::json!({
        "settingsSchema": 2,
        "provider": "local",
        "localEndpoint": endpoint,
        "providerEndpoints": { "local": endpoint },
        "model": "whisper-base",
        "onboardingComplete": true
    });
    fs::write(directory.join("config.json"), config.to_string()).unwrap();

    let wav_path = directory.join("sample.wav");
    let mut writer = hound::WavWriter::create(
        &wav_path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    writer.write_sample::<i16>(100).unwrap();
    writer.finalize().unwrap();

    let child_dir = directory.clone();
    let mut cli = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_dictum-cli"))
            .env("DICTUM_DATA_DIR", child_dir)
            .env("NO_PROXY", "127.0.0.1")
            .arg("transcribe")
            .arg(wav_path)
            .output()
            .unwrap()
    });
    let output = tokio::select! {
        biased;
        connection = listener.accept() => {
            drop(connection.unwrap());
            drop(listener);
            cli.await.unwrap();
            fs::remove_dir_all(directory).unwrap();
            panic!("dictation contacted the retired HTTP provider");
        }
        result = &mut cli => result.unwrap(),
    };
    fs::remove_dir_all(directory).unwrap();

    assert!(!output.status.success());
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains("Download this model"), "{diagnostic}");
}

#[test]
fn transcribe_rejects_the_retired_endpoint_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_dictum-cli"))
        .args([
            "transcribe",
            "audio.wav",
            "--endpoint",
            "http://127.0.0.1:1",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(
        diagnostic.contains("unexpected argument '--endpoint'"),
        "{diagnostic}"
    );
}
