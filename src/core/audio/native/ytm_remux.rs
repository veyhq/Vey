//! WebM/Opus -> Ogg/Opus remux for natively extracted SABR audio.
//! The native engine (yt-rust) returns a complete WebM file; rodio/
//! symphonia cannot decode WebM-Opus, so extracted audio is remuxed
//! here into an Ogg container the existing playback path handles.

fn ebml_width(first: u8) -> Option<usize> {
    if first == 0 {
        return None;
    }
    Some(first.leading_zeros() as usize + 1)
}

/// Read an EBML ID (marker bits kept). Returns (id value, bytes consumed).
fn read_ebml_id(buf: &[u8], pos: usize) -> Option<(u32, usize)> {
    let first = *buf.get(pos)?;
    let width = ebml_width(first)?;
    if width > 4 || pos + width > buf.len() {
        return None;
    }
    let mut v: u32 = 0;
    for k in 0..width {
        v = (v << 8) | u32::from(buf[pos + k]);
    }
    Some((v, width))
}

/// Read an EBML size vint. Returns (Option<value>, bytes consumed);
/// None value means unknown size.
fn read_ebml_size(buf: &[u8], pos: usize) -> Option<(Option<u64>, usize)> {
    let first = *buf.get(pos)?;
    let width = ebml_width(first)?;
    if width > 8 || pos + width > buf.len() {
        return None;
    }
    let mask: u64 = if width == 8 {
        u64::MAX
    } else {
        (1u64 << (8 - width as u32)) - 1
    };
    let mut v: u64 = u64::from(first) & mask;
    for k in 1..width {
        v = (v << 8) | u64::from(buf[pos + k]);
    }
    let unknown = v == mask;
    Some((if unknown { None } else { Some(v) }, width))
}

/// Unsigned vint used inside SimpleBlock headers (track number, lacing 1st).
fn read_block_vint(buf: &[u8], pos: usize) -> Option<(u64, usize)> {
    let first = *buf.get(pos)?;
    let width = ebml_width(first)?;
    if width > 8 || pos + width > buf.len() {
        return None;
    }
    let mask: u64 = if width == 8 {
        u64::MAX
    } else {
        (1u64 << (8 - width as u32)) - 1
    };
    let mut v: u64 = u64::from(first) & mask;
    let mut w = width;
    for k in 1..width {
        v = (v << 8) | u64::from(buf[pos + k]);
    }
    // Signed interpretation for EBML lacing diffs is handled by callers via
    // the returned width; here value is the raw unsigned payload.
    let _ = &mut w;
    Some((v, width))
}

fn block_frame_sizes(
    payload: &[u8],
    lace_pos: usize,
    lace_type: u8,
) -> Option<Vec<(usize, usize)>> {
    // Returns (start, len) of each frame within payload.
    let remaining_start = lace_pos;
    if lace_type == 0 {
        return Some(vec![(remaining_start, payload.len() - remaining_start)]);
    }
    let count = usize::from(*payload.get(lace_pos)?) + 1;
    let mut p = lace_pos + 1;
    let mut sizes: Vec<usize> = Vec::with_capacity(count);
    match lace_type {
        1 => {
            // Xiph
            let mut sum = 0usize;
            for _ in 0..count - 1 {
                let mut s = 0usize;
                loop {
                    let b = *payload.get(p)?;
                    p += 1;
                    s += usize::from(b);
                    if b < 255 {
                        break;
                    }
                }
                sizes.push(s);
                sum += s;
            }
            let total = payload.len() - p;
            if total < sum {
                return None;
            }
            sizes.push(total - sum);
        }
        2 => {
            // Fixed-size frames.
            let total = payload.len() - p;
            let each = total / count;
            for _ in 0..count - 1 {
                sizes.push(each);
            }
            sizes.push(total - each * (count - 1));
        }
        3 => {
            // EBML lacing: first unsigned, rest signed diffs.
            let (first, w) = read_block_vint(payload, p)?;
            p += w;
            let mut prev = first as i64;
            sizes.push(first as usize);
            for _ in 1..count - 1 {
                let (raw, w) = read_block_vint(payload, p)?;
                p += w;
                let bias: i64 = (1i64 << (7 * w as i32 - 1)) - 1;
                prev += raw as i64 - bias;
                if prev < 0 {
                    return None;
                }
                sizes.push(prev as usize);
            }
            let used: usize = sizes.iter().sum();
            let total = payload.len() - p;
            if total < used {
                return None;
            }
            sizes.push(total - used);
        }
        _ => return None,
    }
    let mut frames = Vec::with_capacity(sizes.len());
    let mut at = p;
    for s in sizes {
        frames.push((at, s));
        at += s;
    }
    if at > payload.len() {
        return None;
    }
    Some(frames)
}

pub(super) fn remux_webm_to_ogg(webm: &[u8]) -> Result<Vec<u8>, String> {
    const ID_EBML: u32 = 0x1A45_DFA3;
    const ID_SEGMENT: u32 = 0x1853_8067;
    const ID_TRACKS: u32 = 0x1654_AE6B;
    const ID_TRACK_ENTRY: u32 = 0xAE;
    const ID_TRACK_NUMBER: u32 = 0xD7;
    const ID_CODEC_ID: u32 = 0x86;
    const ID_CODEC_PRIVATE: u32 = 0x63A2;
    const ID_CLUSTER: u32 = 0x1F43_B675;
    const ID_SIMPLE_BLOCK: u32 = 0xA3;
    const ID_BLOCK_GROUP: u32 = 0xA0;
    const ID_BLOCK: u32 = 0xA1;

    let mut audio_track: Option<u64> = None;
    let mut codec_private: Option<Vec<u8>> = None;
    let mut packets: Vec<Vec<u8>> = Vec::new();

    fn handle_block(payload: &[u8], audio_track: Option<u64>, packets: &mut Vec<Vec<u8>>) {
        let Some((track, w)) = read_block_vint(payload, 0) else {
            return;
        };
        if audio_track.is_some_and(|t| t != track) {
            return;
        }
        // int16 relative timestamp (2 bytes, big-endian) then flags.
        let Some(&flags) = payload.get(w + 2) else {
            return;
        };
        let lace_type = (flags >> 1) & 0x3;
        let header_len = w + 3 + if lace_type == 0 { 0 } else { 1 };
        if let Some(frames) = block_frame_sizes(payload, header_len, lace_type) {
            for (start, len) in frames {
                if len > 0 && start + len <= payload.len() {
                    packets.push(payload[start..start + len].to_vec());
                }
            }
        }
    }

    fn walk(
        buf: &[u8],
        mut pos: usize,
        end: usize,
        audio_track: &mut Option<u64>,
        codec_private: &mut Option<Vec<u8>>,
        packets: &mut Vec<Vec<u8>>,
        in_cluster: bool,
    ) {
        while pos < end {
            let Some((id, id_len)) = read_ebml_id(buf, pos) else {
                break;
            };
            pos += id_len;
            let Some((size, size_len)) = read_ebml_size(buf, pos) else {
                break;
            };
            pos += size_len;
            let content_end = match size {
                Some(s) => (pos + s as usize).min(end),
                None => end,
            };
            match id {
                ID_EBML => {}
                ID_SEGMENT | ID_TRACKS | ID_CLUSTER => {
                    walk(
                        buf,
                        pos,
                        content_end,
                        audio_track,
                        codec_private,
                        packets,
                        id == ID_CLUSTER,
                    );
                }
                ID_TRACK_ENTRY => {
                    let mut num: Option<u64> = None;
                    let mut codec: Option<Vec<u8>> = None;
                    let mut priv_bytes: Option<Vec<u8>> = None;
                    let mut p = pos;
                    while p < content_end {
                        let Some((cid, cl)) = read_ebml_id(buf, p) else {
                            break;
                        };
                        p += cl;
                        let Some((cs, cl2)) = read_ebml_size(buf, p) else {
                            break;
                        };
                        p += cl2;
                        let cend = cs.map_or(content_end, |s| (p + s as usize).min(content_end));
                        match cid {
                            ID_TRACK_NUMBER => {
                                let mut v: u64 = 0;
                                for b in &buf[p..cend] {
                                    v = (v << 8) | u64::from(*b);
                                }
                                num = Some(v);
                            }
                            ID_CODEC_ID => codec = Some(buf[p..cend].to_vec()),
                            ID_CODEC_PRIVATE => priv_bytes = Some(buf[p..cend].to_vec()),
                            _ => {}
                        }
                        p = if cs.is_some() { cend } else { content_end };
                    }
                    if num.is_some() && codec.as_deref() == Some(b"A_OPUS".as_slice()) {
                        *audio_track = num;
                        *codec_private = priv_bytes;
                    }
                }
                ID_SIMPLE_BLOCK if in_cluster => {
                    handle_block(&buf[pos..content_end], *audio_track, packets);
                }
                ID_BLOCK_GROUP if in_cluster => {
                    // Children: Block (0xA1) carries the frame data.
                    let mut p = pos;
                    while p < content_end {
                        let Some((cid, cl)) = read_ebml_id(buf, p) else {
                            break;
                        };
                        p += cl;
                        let Some((cs, cl2)) = read_ebml_size(buf, p) else {
                            break;
                        };
                        p += cl2;
                        let cend = cs.map_or(content_end, |s| (p + s as usize).min(content_end));
                        if cid == ID_BLOCK {
                            handle_block(&buf[p..cend], *audio_track, packets);
                        }
                        p = if cs.is_some() { cend } else { content_end };
                    }
                }
                _ => {}
            }
            pos = if size.is_some() { content_end } else { end };
        }
    }

    walk(
        webm,
        0,
        webm.len(),
        &mut audio_track,
        &mut codec_private,
        &mut packets,
        false,
    );
    if packets.is_empty() {
        return Err("no Opus packets found in WebM".to_string());
    }

    let head = build_opus_head(codec_private.as_deref());
    let mut writer = opus_pure::OggOpusWriter::new(Vec::new(), head).map_err(|e| e.to_string())?;
    let mut written = 0usize;
    for packet in &packets {
        match writer.write_packet(packet) {
            Ok(()) => written += 1,
            Err(_) => { /* skip a corrupt packet; decode resyncs on the next */ }
        }
    }
    if written == 0 {
        return Err("no Opus packets could be muxed".to_string());
    }
    eprintln!(
        "[remux] {} packets collected, {} written",
        packets.len(),
        written
    );
    writer.finish().map_err(|e| e.to_string())
}

fn build_opus_head(codec_private: Option<&[u8]>) -> opus_pure::OpusHead {
    let mut channels: u8 = 2;
    let mut pre_skip: u16 = opus_pure::OpusHead::RECOMMENDED_PRE_SKIP;
    let mut sample_rate: u32 = 48_000;
    let mut gain: i16 = 0;
    if let Some(cp) = codec_private {
        if cp.len() >= 19 && &cp[0..8] == b"OpusHead" {
            channels = cp[9].clamp(1, 2);
            pre_skip = u16::from_le_bytes([cp[10], cp[11]]);
            sample_rate = u32::from_le_bytes([cp[12], cp[13], cp[14], cp[15]]);
            gain = i16::from_le_bytes([cp[16], cp[17]]);
        }
    }
    opus_pure::OpusHead {
        channel_count: channels,
        pre_skip,
        input_sample_rate: sample_rate,
        output_gain_q8: gain,
        mapping_family: 0,
        stream_count: 1,
        coupled_count: if channels >= 2 { 1 } else { 0 },
        channel_mapping: Vec::new(),
    }
}
