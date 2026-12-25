//! 朗读英文候选：macOS 上用系统自带的 `/usr/bin/say` 离线合成，不联网、不阻塞 IMK 主线程。

#[cfg(not(test))]
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::mpsc::{self, Sender};

#[cfg(not(test))]
static SENDER: OnceLock<Sender<String>> = OnceLock::new();

/// 朗读一个词：立刻返回，合成在专用后台线程排队执行。
pub fn speak(word: &str) {
    #[cfg(not(test))]
    speak_macos(word);

    #[cfg(test)]
    let _ = word;
}

#[cfg(not(test))]
fn speak_macos(word: &str) {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return;
    }
    let sender = SENDER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<String>();
        if let Err(error) = std::thread::Builder::new()
            .name("yima-speak".to_owned())
            .spawn(move || worker(receiver))
        {
            tracing::warn!(%error, "failed to spawn macOS speech thread");
        }
        sender
    });
    if sender.send(trimmed.to_owned()).is_err() {
        tracing::warn!("speech thread has exited; skipping pronunciation");
    }
}

#[cfg(not(test))]
fn worker(receiver: mpsc::Receiver<String>) {
    while let Ok(word) = receiver.recv() {
        let status = std::process::Command::new("/usr/bin/say")
            .arg("--")
            .arg(&word)
            .status();
        match status {
            Ok(exit) if exit.success() => tracing::info!(word, "finished speaking"),
            Ok(exit) => tracing::warn!(word, %exit, "macOS say command failed"),
            Err(error) => tracing::warn!(word, %error, "failed to invoke /usr/bin/say"),
        }
    }
}
