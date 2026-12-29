//! What one connection carries, for the numbers a member can read and copy.

use libwebrtc::stats::RtcStats;
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct PeerStats {
    pub user: String,
    pub audio_packets: u64,
    pub audio_level: f32,
    pub audio_concealed: f64,
    pub video_in: u32,
    pub video_out: u32,
    pub video_out_height: u32,
    pub encode_ms: f64,
    pub encoder: String,
    pub decoder: String,
    pub available_kbps: f64,
    pub limited_by: String,
    pub rtt_ms: f64,
}

pub fn summarize(user: &str, level: f32, reports: &[RtcStats]) -> PeerStats {
    let mut stats = PeerStats {
        user: user.into(),
        audio_level: level,
        ..Default::default()
    };
    for report in reports {
        match report {
            RtcStats::InboundRtp(inbound) if inbound.stream.kind == "audio" => {
                stats.audio_packets += inbound.received.packets_received;
                stats.audio_concealed += inbound.inbound.concealed_samples as f64;
            }
            RtcStats::InboundRtp(inbound) => {
                stats.video_in += inbound.inbound.frames_decoded;
                stats.decoder = inbound.inbound.decoder_implementation.clone();
            }
            RtcStats::OutboundRtp(outbound) if outbound.stream.kind == "video" => {
                let sent = &outbound.outbound;
                stats.video_out += sent.frames_encoded;
                stats.video_out_height = sent.frame_height;
                stats.encode_ms =
                    sent.total_encode_time * 1000.0 / f64::from(sent.frames_encoded.max(1));
                stats.encoder = sent.encoder_implementation.clone();
                stats.limited_by = format!("{:?}", sent.quality_limitation_reason);
            }
            RtcStats::CandidatePair(pair) if pair.candidate_pair.nominated => {
                stats.available_kbps = pair.candidate_pair.available_outgoing_bitrate / 1000.0;
                stats.rtt_ms = pair.candidate_pair.current_round_trip_time * 1000.0;
            }
            _ => {}
        }
    }
    stats
}
