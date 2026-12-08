use std::ffi::c_void;
use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum SmtcCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekTo(u64),
    SeekBy(i64),
}

pub struct SmtcController {
    controls: Option<MediaControls>,
}

impl SmtcController {
    pub fn init(hwnd: Option<*mut c_void>, tx: mpsc::UnboundedSender<SmtcCommand>) -> Self {
        let config = PlatformConfig {
            dbus_name: "flopytubem",
            display_name: "FlopyTubeM",
            hwnd,
        };
        let Ok(mut controls) = MediaControls::new(config) else {
            return Self { controls: None };
        };

        let attach_res = controls.attach(move |event| {
            let cmd = match event {
                MediaControlEvent::Play => Some(SmtcCommand::Play),
                MediaControlEvent::Pause => Some(SmtcCommand::Pause),
                MediaControlEvent::Toggle => Some(SmtcCommand::Toggle),
                MediaControlEvent::Next => Some(SmtcCommand::Next),
                MediaControlEvent::Previous => Some(SmtcCommand::Previous),
                MediaControlEvent::Stop => Some(SmtcCommand::Stop),
                MediaControlEvent::SetPosition(pos) => {
                    Some(SmtcCommand::SeekTo(pos.0.as_millis() as u64))
                }
                MediaControlEvent::Seek(dir) => Some(SmtcCommand::SeekBy(match dir {
                    SeekDirection::Forward => 10_000,
                    SeekDirection::Backward => -10_000,
                })),
                MediaControlEvent::SeekBy(dir, dur) => {
                    let delta = dur.as_millis() as i64;
                    Some(SmtcCommand::SeekBy(match dir {
                        SeekDirection::Forward => delta,
                        SeekDirection::Backward => -delta,
                    }))
                }
                _ => None,
            };
            if let Some(c) = cmd {
                let _ = tx.send(c);
            }
        });

        if attach_res.is_err() {
            return Self { controls: None };
        }
        Self {
            controls: Some(controls),
        }
    }

    pub fn set_metadata(
        &mut self,
        title: &str,
        artist: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        duration_ms: u64,
    ) {
        let Some(ref mut controls) = self.controls else {
            return;
        };
        let _ = controls.set_metadata(MediaMetadata {
            title: Some(title),
            artist: Some(artist),
            album,
            cover_url,
            duration: (duration_ms > 0).then(|| Duration::from_millis(duration_ms)),
        });
    }

    pub fn set_playback(&mut self, is_playing: bool, position_ms: u64, stopped: bool) {
        let Some(ref mut controls) = self.controls else {
            return;
        };
        let progress = Some(MediaPosition(Duration::from_millis(position_ms)));
        let pb = if stopped {
            MediaPlayback::Stopped
        } else if is_playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        let _ = controls.set_playback(pb);
    }
}
