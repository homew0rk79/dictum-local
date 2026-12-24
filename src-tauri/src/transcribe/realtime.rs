use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealtimeEvent {
    Partial(String),
    /// Cumulative raw captions, plus the latest endpoint as it will appear in Final.
    Committed {
        text: String,
        segment: String,
    },
    Final(String),
    Error(String),
}

pub struct RealtimeSession {
    pub(super) audio_tx: mpsc::Sender<Vec<i16>>,
    pub events: mpsc::Receiver<RealtimeEvent>,
}

impl RealtimeSession {
    pub fn native(options: &super::TranscribeOpts, root: &std::path::Path) -> anyhow::Result<Self> {
        super::live_vendors::native(options, root)
    }

    pub fn sender(&self) -> mpsc::Sender<Vec<i16>> {
        self.audio_tx.clone()
    }
}
