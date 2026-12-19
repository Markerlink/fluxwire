use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::Mutex;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct TtsEngine {
    active_pid: Arc<Mutex<Option<u32>>>,
}

impl TtsEngine {
    pub fn new() -> Self {
        Self {
            active_pid: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn speak(&self, text: String, voice_id: String) -> Result<String, String> {
        let clean: String = text.trim().chars().take(240).collect();
        if clean.is_empty() {
            return Ok("Пустой текст".into());
        }

        if let Some(pid) = self.active_pid.lock().await.take() {
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("taskkill")
                    .args(["/F", "/PID", &pid.to_string()])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .await;
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .output()
                    .await;
            }
        }

        let (se_voice, rate_str, espeak_voice, pitch_str, speed_str, win_rate) =
            match voice_id.as_str() {
                "male_artem" => ("Maxim", "0.92", "ru+m3", "32", "145", -1),
                "female_alisa" => ("Tatyana", "1.03", "ru+f3", "58", "160", 1),
                "female_elena" => ("Tatyana", "0.98", "ru+f4", "68", "152", 0),
                _ => ("Maxim", "1.00", "ru+m1", "46", "155", 0),
            };

        let mp3_path: PathBuf = std::env::temp_dir().join("fluxwire_tts.mp3");

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .unwrap_or_default();

        let encoded = urlencoding_simple(&clean);
        let url = format!(
            "https://api.streamelements.com/kappa/v2/speech?voice={}&text={}",
            se_voice, encoded
        );

        let mut mp3_ready = false;
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if bytes.len() > 256 && tokio::fs::write(&mp3_path, &bytes).await.is_ok() {
                        mp3_ready = true;
                    }
                }
            }
        }

        let pid_holder = self.active_pid.clone();

        #[cfg(target_os = "windows")]
        {
            let _ = (rate_str, espeak_voice, pitch_str, speed_str);
            if mp3_ready {
                let path_esc = mp3_path.to_string_lossy().replace('\'', "''");
                let ps_script = format!(
                    "Add-Type -AssemblyName presentationCore; \
                     $p = New-Object System.Windows.Media.MediaPlayer; \
                     $p.Open([Uri]'{}');$p.Play(); \
                     $i = 0; while (-not$p.NaturalDuration.HasTimeSpan -and $i -lt 40) {{ Start-Sleep -Milliseconds 100; $i++ }}; \
                     if ($p.NaturalDuration.HasTimeSpan) {{ Start-Sleep -Milliseconds ([int]$p.NaturalDuration.TimeSpan.TotalMilliseconds + 250) }} else {{ Start-Sleep -Seconds 4 }}",
                    path_esc
                );
                if let Ok(mut proc) = Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    *pid_holder.lock().await = proc.id();
                    tokio::spawn(async move {
                        let _ = proc.wait().await;
                        *pid_holder.lock().await = None;
                    });
                    return Ok(format!("TTS онлайн ({})", voice_id));
                }
            }

            let text_esc = clean.replace('\'', "''");
            let ps_tts = format!(
                "Add-Type -AssemblyName System.Speech; \
                 $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                 $s.Rate = {};$s.Speak('{}')",
                win_rate, text_esc
            );
            if let Ok(mut proc) = Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_tts])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                *pid_holder.lock().await = proc.id();
                tokio::spawn(async move {
                    let _ = proc.wait().await;
                    *pid_holder.lock().await = None;
                });
                return Ok(format!("TTS Windows ({})", voice_id));
            }
            return Err("Не удалось запустить PowerShell TTS на Windows".into());
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = win_rate;
            let wav_path: PathBuf = std::env::temp_dir().join("fluxwire_tts.wav");

            if mp3_ready {
                let mp3_str = mp3_path.to_string_lossy().to_string();
                let mp3_player = Command::new("mpv")
                    .args(["--no-video", "--really-quiet", &format!("--speed={}", rate_str), &mp3_str])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .or_else(|_| {
                        Command::new("ffplay")
                            .args(["-nodisp", "-autoexit", "-loglevel", "quiet", &mp3_str])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                    })
                    .or_else(|_| {
                        Command::new("gst-play-1.0")
                            .args(["--quiet", &mp3_str])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                    });

                if let Ok(mut proc) = mp3_player {
                    *pid_holder.lock().await = proc.id();
                    tokio::spawn(async move {
                        let _ = proc.wait().await;
                        *pid_holder.lock().await = None;
                    });
                    return Ok(format!("TTS онлайн ({})", voice_id));
                }
            }

            let wav_str = wav_path.to_string_lossy().to_string();
            let synth_status = Command::new("espeak-ng")
                .args(["-v", espeak_voice, "-p", pitch_str, "-s", speed_str, "-w", &wav_str, &clean])
                .status()
                .await;

            if let Ok(st) = synth_status {
                if st.success() {
                    let wav_player = Command::new("pw-play")
                        .arg(&wav_str)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .or_else(|_| {
                            Command::new("paplay")
                                .arg(&wav_str)
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .spawn()
                        });

                    if let Ok(mut proc) = wav_player {
                        *pid_holder.lock().await = proc.id();
                        tokio::spawn(async move {
                            let _ = proc.wait().await;
                            *pid_holder.lock().await = None;
                        });
                        return Ok(format!("TTS локальный ({})", voice_id));
                    } else {
                        return Err("Не найден pw-play или paplay для вывода звука".into());
                    }
                }
            }

            Err("Установите espeak-ng и pipewire-pulse в системе".into())
        }
    }
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

impl Default for TtsEngine {
    fn default() -> Self {
        Self::new()
    }
}
