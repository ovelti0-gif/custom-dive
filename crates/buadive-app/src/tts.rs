//! Optional Windows speech. Only the final answer goes to the local process, through stdin.
use crate::install::piper;
use anyhow::{anyhow, ensure, Result};
use buadive_voice::{SpeechFeedbackGuard, VoiceEngine};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, watch},
};

/// A single consumer owns the speaker. A new request supersedes the previous answer.
pub struct Speaker {
    pending: watch::Sender<Option<String>>,
    guard: SpeechFeedbackGuard,
}

impl Speaker {
    pub fn start(rt: &tokio::runtime::Runtime, voice: VoiceEngine) -> Self {
        let (pending, mut requests) = watch::channel::<Option<String>>(None);
        let guard = voice.speech_guard().clone();
        rt.spawn(async move {
            while requests.changed().await.is_ok() {
                let Some(text) = requests.borrow_and_update().clone() else {
                    continue;
                };
                let guard = voice.speech_guard();
                let Ok(dir) = piper::directory() else {
                    continue;
                };
                if !piper::ready(&dir) {
                    continue;
                }
                let Some(spoken) = guard.begin_utterance(&text, 0) else {
                    continue;
                };
                // A new task may have replaced the reply during the disk checks.
                if requests.has_changed().unwrap_or(true) {
                    guard.cancel_on_barge_in();
                    continue;
                }
                voice.monitor_feedback();
                crate::notch::wake();
                let (tx, rx) = mpsc::channel(6);
                let active = guard.clone();
                let device =
                    tokio::task::spawn_blocking(move || buadive_voice::play_speech(rx, active));
                let result = tokio::select! {
                    result = synthesize(&dir,&spoken,tx) => result,
                    _ = interrupted(guard) => Ok(()),
                };
                if let Err(e) = result {
                    tracing::warn!("Local speech synthesis failed: {e:#}");
                }
                if let Ok(Err(e)) = device.await {
                    tracing::warn!("Local speech playback failed: {e:#}");
                }
                guard.finish_utterance();
                crate::notch::wake();
            }
        });
        Self { pending, guard }
    }

    pub fn stop(&self) {
        self.pending.send_replace(None);
        self.guard.cancel_on_barge_in();
    }

    pub fn read(&self, answer: &str) {
        if self.guard.mode() != buadive_core::VoiceFeedbackMode::Silent && !answer.trim().is_empty()
        {
            self.pending.send_replace(Some(answer.to_owned()));
        }
    }
}

async fn interrupted(guard: &SpeechFeedbackGuard) {
    while guard.is_speaking() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Feed bounded lines for low time to first audio. Never split UTF-8 inside a code point.
fn phrases(text: &str) -> String {
    let mut out = String::new();
    let mut len = 0;
    for word in text.split_whitespace() {
        if len > 0 {
            if len >= 180 || (len >= 65 && out.ends_with(['.', '?', '!'])) {
                out.push('\n');
                len = 0;
            } else {
                out.push(' ');
            }
        }
        for c in word.chars() {
            if len == 300 {
                out.push('\n');
                len = 0;
            }
            out.push(c);
            len += 1;
        }
    }
    out.push('\n');
    out
}

async fn synthesize(dir: &Path, text: &str, audio: mpsc::Sender<Vec<i16>>) -> Result<()> {
    let mut child = tokio::process::Command::new(dir.join("piper/piper.exe"))
        .current_dir(dir)
        .args(["--model", piper::MODEL, "--output_raw"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("Missing Piper input"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("Missing Piper audio"))?;
    let write = async move {
        stdin.write_all(phrases(text).as_bytes()).await?;
        drop(stdin);
        Ok::<_, anyhow::Error>(())
    };
    let read = async move {
        let mut buf = [0u8; 4096];
        let mut spare = 0;
        let mut received = false;
        loop {
            let n = tokio::time::timeout(Duration::from_secs(30), stdout.read(&mut buf[spare..]))
                .await??;
            if n == 0 {
                break;
            }
            let used = spare + n;
            let pcm = buf[..used]
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]))
                .collect();
            spare = used % 2;
            if spare != 0 {
                buf[0] = buf[used - 1];
            }
            if used >= 2 {
                audio
                    .send(pcm)
                    .await
                    .map_err(|_| anyhow!("Playback closed"))?;
                received = true;
            }
        }
        ensure!(
            received && spare == 0,
            "Missing or incomplete speech samples"
        );
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(write, read)?;
    ensure!(child.wait().await?.success(), "Piper exited with an error");
    Ok(())
}

#[test]
fn long_replies_keep_all_words_and_bound_the_first_chunk() {
    let text = format!("{}{}", "A short sentence. ".repeat(42), "語".repeat(601));
    let split = phrases(&text);
    assert!(split.lines().count() > 4);
    assert!(split.lines().all(|line| line.chars().count() <= 340));
    assert_eq!(
        text.split_whitespace().collect::<String>(),
        split.split_whitespace().collect::<String>()
    );
}

#[tokio::test]
#[ignore = "Downloads pinned Windows Piper voice into a test folder and synthesizes without playing audio"]
async fn verify_local_voice() -> Result<()> {
    let dir = std::env::var_os("BUADIVE_PIPER_TEST_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("buadive-piper-{}", std::process::id()))
        });
    piper::install(dir.clone(), |_| {}).await?;
    ensure!(piper::ready(&dir));
    let (tx, mut rx) = mpsc::channel(6);
    let consume = async {
        let mut samples: Vec<i16> = Vec::new();
        while let Some(block) = rx.recv().await {
            samples.extend(block);
        }
        ensure!(samples.len() > 8000 && samples.iter().any(|s| s.unsigned_abs() > 500));
        println!("Received {} real 16 kHz samples", samples.len());
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(
        synthesize(&dir, "Hello, this is a local voice test.", tx),
        consume
    )?;
    Ok(())
}
