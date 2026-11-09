use std::sync::Mutex;

use orchestator_core::ports::OutputSink;
use serde::Serialize;
use tauri::ipc::Channel;

use crate::utf8_stream::Utf8Stream;

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TermEvent {
    Output { data: String },
    Exit { code: Option<i32> },
}

/// Reenvía la salida del PTY a la pestaña xterm por un Channel de Tauri.
pub struct ChannelSink {
    channel: Channel<TermEvent>,
    decoder: Mutex<Utf8Stream>,
}

impl ChannelSink {
    pub fn new(channel: Channel<TermEvent>) -> Self {
        Self {
            channel,
            decoder: Mutex::new(Utf8Stream::default()),
        }
    }
}

impl OutputSink for ChannelSink {
    fn on_output(&self, data: &[u8]) {
        let text = self.decoder.lock().unwrap().push(data);
        if !text.is_empty() {
            let _ = self.channel.send(TermEvent::Output { data: text });
        }
    }

    fn on_exit(&self, code: Option<i32>) {
        let _ = self.channel.send(TermEvent::Exit { code });
    }
}
