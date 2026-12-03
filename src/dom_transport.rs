//! PHP `App\Support\DomTransport` (with `App\Support\HtmlMinifier`): the experimental DOM
//! transport — policy, HTML minification, explicit-boundary chunking, gzip, the flat / nested /
//! chunked DOM codecs, MessagePack and the length-prefixed binary stream frames — plus the POS
//! demo's catalog source (`Pos\PosCatalogSource`) and stream (`Pos\PosCatalogStream`).
//!
//! Settings mirror PHP `config/dom_transport.php`, read from the same environment variables.

use std::sync::OnceLock;

use scraper::{ElementRef, Html, Node};
use serde_json::{Value, json};

/* Settings ------------------------------------------------------------------------------------ */

/// Runtime policy for the DOM transport. Values are loaded through Laravel's typed config.
#[derive(Clone, Debug)]
pub struct Settings {
    pub enabled: bool,
    pub compression: String,
    pub gzip_level: u8,
    pub min_bytes: usize,
    pub inline_max_bytes: i64,
    pub inline_max_elements: i64,
    pub inline_max_nodes: i64,
    pub inline_max_depth: i64,
    pub container_attribute: String,
    pub item_attribute: String,
    pub max_packet_bytes: i64,
    pub hard_packet_bytes: i64,
    pub max_packet_elements: i64,
    pub items_per_packet: i64,
    pub max_live_items: i64,
    pub max_packets: i64,
    pub overscan_viewports: i64,
    pub main_thread_budget_ms: i64,
    pub algorithm: String,
    pub stream_version: i64,
    pub max_frame_bytes: i64,
    pub demo_enabled: bool,
    pub demo_catalog_items: i64,
    pub demo_items_per_packet: i64,
    pub hard_max_source_bytes: i64,
    pub hard_max_elements: i64,
    pub hard_max_nodes: i64,
}

impl Settings {
    #[must_use]
    pub fn configured() -> Self {
        let app_config = laravel::config();
        let config = app_config.section::<crate::config::DomTransportSettings>();
        Self {
            enabled: config.enabled,
            compression: config.compression.clone(),
            gzip_level: u8::try_from(config.gzip_level).unwrap_or(6),
            min_bytes: usize::try_from(config.compression_min_bytes).unwrap_or(0),
            inline_max_bytes: config.inline_max_bytes,
            inline_max_elements: config.inline_max_elements,
            inline_max_nodes: config.inline_max_nodes,
            inline_max_depth: config.inline_max_depth,
            container_attribute: "data-dom-chunk-container".into(),
            item_attribute: "data-dom-chunk-item".into(),
            max_packet_bytes: config.max_packet_bytes,
            hard_packet_bytes: config.hard_packet_bytes,
            max_packet_elements: config.max_packet_elements,
            items_per_packet: config.items_per_packet,
            max_live_items: config.max_live_items,
            max_packets: config.max_packets,
            overscan_viewports: config.overscan_viewports,
            main_thread_budget_ms: config.main_thread_budget_ms,
            algorithm: "explicit-boundary-greedy-v1".into(),
            stream_version: 1,
            max_frame_bytes: config.max_frame_bytes,
            demo_enabled: config.demo_enabled,
            demo_catalog_items: config.demo_catalog_items,
            demo_items_per_packet: config.demo_items_per_packet,
            hard_max_source_bytes: config.hard_max_source_bytes,
            hard_max_elements: config.hard_max_elements,
            hard_max_nodes: config.hard_max_nodes,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            compression: "gzip".to_owned(),
            gzip_level: 6,
            min_bytes: 1_024,
            inline_max_bytes: 51_200,
            inline_max_elements: 1_500,
            inline_max_nodes: 2_500,
            inline_max_depth: 32,
            container_attribute: "data-dom-chunk-container".to_owned(),
            item_attribute: "data-dom-chunk-item".to_owned(),
            max_packet_bytes: 32_768,
            hard_packet_bytes: 65_536,
            max_packet_elements: 800,
            items_per_packet: 25,
            max_live_items: 100,
            max_packets: 100,
            overscan_viewports: 2,
            main_thread_budget_ms: 8,
            algorithm: "explicit-boundary-greedy-v1".to_owned(),
            stream_version: 1,
            max_frame_bytes: 73_728,
            demo_enabled: true,
            demo_catalog_items: 240,
            demo_items_per_packet: 10,
            hard_max_source_bytes: 1_048_576,
            hard_max_elements: 5_000,
            hard_max_nodes: 8_000,
        }
    }
}

/* HtmlMinifier -------------------------------------------------------------------------------- */

/// PHP `HtmlMinifier::compress()`: collapses whitespace in text nodes and outside quotes inside
/// tags; `<pre> <textarea> <script> <style> <template>` and conditional comments stay untouched.
#[must_use]
pub fn minify(html: &str) -> String {
    const WS: &[char] = &[' ', '\t', '\n', '\r', '\x0B'];
    if html.trim_matches(WS).is_empty() {
        return html.to_owned();
    }
    let (protected, keep) = protect(html);
    let mut out = squeeze(&protected).trim_matches(WS).to_owned();
    for (token, original) in keep.iter().rev() {
        out = out.replace(token, original);
    }
    out
}

/// Replaces untouchable blocks with `\0htmlminN\0` placeholders.
fn protect(html: &str) -> (String, Vec<(String, String)>) {
    let mut keep = Vec::new();
    let mut text = html.to_owned();
    let mut stash = |text: &mut String, start: usize, end: usize| {
        let token = format!("\0htmlmin{}\0", keep.len());
        keep.push((token.clone(), text[start..end].to_owned()));
        text.replace_range(start..end, &token);
        start + token.len()
    };

    // 條件註解：<!--[if … <![endif]-->
    let mut from = 0;
    while let Some(start) = find_ci(&text, "<!--[if", from) {
        let Some(end) = find_ci(&text, "<![endif]-->", start) else {
            break;
        };
        from = stash(&mut text, start, end + "<![endif]-->".len());
    }
    for tag in ["pre", "textarea", "script", "style", "template"] {
        let mut from = 0;
        while let Some(start) = find_open_tag(&text, tag, from) {
            let Some(open_end) = text[start..].find('>').map(|i| start + i + 1) else {
                break;
            };
            let Some(close) = find_close_tag(&text, tag, open_end) else {
                break;
            };
            from = stash(&mut text, start, close);
        }
    }
    (text, keep)
}

/// Case-insensitive `find` from byte offset `from` (ASCII needles only).
fn find_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let lower = haystack[from..].to_ascii_lowercase();
    lower.find(&needle.to_ascii_lowercase()).map(|i| i + from)
}

/// `<tag\b`
fn find_open_tag(text: &str, tag: &str, mut from: usize) -> Option<usize> {
    let needle = format!("<{tag}");
    loop {
        let start = find_ci(text, &needle, from)?;
        let next = text[start + needle.len()..].chars().next();
        if next.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
            return Some(start);
        }
        from = start + needle.len();
    }
}

/// End offset of `</tag\s*>` after `from`.
fn find_close_tag(text: &str, tag: &str, mut from: usize) -> Option<usize> {
    let needle = format!("</{tag}");
    loop {
        let start = find_ci(text, &needle, from)?;
        let rest = &text[start + needle.len()..];
        let trimmed = rest.trim_start();
        if trimmed.starts_with('>') {
            return Some(start + needle.len() + (rest.len() - trimmed.len()) + 1);
        }
        from = start + needle.len();
    }
}

/// Splits into `<…>` tags and text, squeezing each.
fn squeeze(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        match rest.find('<') {
            Some(0) => match rest.find('>') {
                Some(end) => {
                    out.push_str(&squeeze_tag(&rest[..=end]));
                    rest = &rest[end + 1..];
                }
                None => {
                    collapse_into(&mut out, rest);
                    break;
                }
            },
            Some(index) => {
                collapse_into(&mut out, &rest[..index]);
                rest = &rest[index..];
            }
            None => {
                collapse_into(&mut out, rest);
                break;
            }
        }
    }
    out
}

/// PCRE `\s+` → one space (`\s` = space, \t, \n, \v, \f, \r).
fn collapse_into(out: &mut String, text: &str) {
    let mut in_space = false;
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r') {
            if !in_space {
                out.push(' ');
                in_space = true;
            }
        } else {
            out.push(c);
            in_space = false;
        }
    }
}

/// Whitespace outside quotes only.
fn squeeze_tag(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len());
    let mut chars = tag.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' || c == '\'' {
            // 引號區段：找得到收尾引號才整段保留（PHP alternation 的行為）
            let rest: String = chars.clone().collect();
            if let Some(end) = rest.find(c) {
                out.push(c);
                out.push_str(&rest[..end]);
                out.push(c);
                for _ in 0..=rest[..end].chars().count() {
                    chars.next();
                }
                continue;
            }
            out.push(c);
        } else if matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r') {
            while chars
                .peek()
                .is_some_and(|n| matches!(n, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r'))
            {
                chars.next();
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/* Parsing and analysis ------------------------------------------------------------------------ */

/// An HTML fragment parsed like PHP's `loadHTML` wrapper: the top-level nodes are the children of
/// the fragment's root element.
fn parse(html: &str) -> Html {
    Html::parse_fragment(html)
}

/// PHP `DomTransportMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub source_bytes: i64,
    pub elements: i64,
    pub nodes: i64,
    pub max_depth: i64,
    pub max_children: i64,
    pub chunk_containers: i64,
    pub chunk_items: i64,
}

impl Metrics {
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "source_bytes": self.source_bytes,
            "elements": self.elements,
            "nodes": self.nodes,
            "max_depth": self.max_depth,
            "max_children": self.max_children,
            "chunk_containers": self.chunk_containers,
            "chunk_items": self.chunk_items,
        })
    }
}

/// PHP `DomTransportAnalyzer::analyze()`.
#[must_use]
pub fn analyze(html: &str, container_attribute: &str, item_attribute: &str) -> Metrics {
    let document = parse(html);
    let mut metrics = Metrics {
        source_bytes: html.len() as i64,
        ..Metrics::default()
    };
    let mut stack: Vec<(ego_tree::NodeRef<'_, Node>, i64, bool)> = document
        .root_element()
        .children()
        .rev()
        .map(|n| (n, 1, false))
        .collect();
    while let Some((node, depth, parent_is_container)) = stack.pop() {
        metrics.nodes += 1;
        metrics.max_depth = metrics.max_depth.max(depth);
        let Node::Element(element) = node.value() else { continue };
        metrics.elements += 1;
        let is_container = element.attr(container_attribute).is_some();
        if is_container {
            metrics.chunk_containers += 1;
        }
        if parent_is_container && element.attr(item_attribute).is_some() {
            metrics.chunk_items += 1;
        }
        let children: Vec<_> = node.children().collect();
        metrics.max_children = metrics.max_children.max(children.len() as i64);
        for child in children.into_iter().rev() {
            stack.push((child, depth + 1, is_container));
        }
    }
    metrics
}

/// PHP `DomTransportDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Passthrough,
    InlineHtml,
    MarkedChunks,
    VirtualizationRequired,
    Rejected,
}

impl Decision {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passthrough => "passthrough",
            Self::InlineHtml => "inline-html",
            Self::MarkedChunks => "marked-chunks",
            Self::VirtualizationRequired => "virtualization-required",
            Self::Rejected => "rejected",
        }
    }
}

/// PHP `DomTransportPolicy::evaluate()`.
#[must_use]
pub fn evaluate(html: &str, settings: &Settings) -> (Decision, Metrics, Vec<&'static str>) {
    let metrics = analyze(html, &settings.container_attribute, &settings.item_attribute);
    if !settings.enabled {
        return (Decision::Passthrough, metrics, Vec::new());
    }
    let over = |checks: &[(&'static str, i64, i64)]| -> Vec<&'static str> {
        checks
            .iter()
            .filter(|(_, limit, value)| *value > (*limit).max(1))
            .map(|(name, _, _)| *name)
            .collect()
    };
    let hard = over(&[
        ("max_source_bytes", settings.hard_max_source_bytes, metrics.source_bytes),
        ("max_elements", settings.hard_max_elements, metrics.elements),
        ("max_nodes", settings.hard_max_nodes, metrics.nodes),
    ]);
    if !hard.is_empty() {
        return (Decision::Rejected, metrics, hard);
    }
    let inline = over(&[
        ("max_bytes", settings.inline_max_bytes, metrics.source_bytes),
        ("max_elements", settings.inline_max_elements, metrics.elements),
        ("max_nodes", settings.inline_max_nodes, metrics.nodes),
        ("max_depth", settings.inline_max_depth, metrics.max_depth),
    ]);
    if inline.is_empty() {
        return (Decision::InlineHtml, metrics, Vec::new());
    }
    if metrics.chunk_containers > 0 && metrics.chunk_items > 0 {
        return (Decision::MarkedChunks, metrics, inline);
    }
    (Decision::VirtualizationRequired, metrics, inline)
}

/* Chunk planner, compressor, transport ---------------------------------------------------------- */

/// One transport packet (PHP's packet arrays).
#[derive(Clone, Debug)]
pub struct Packet {
    pub id: String,
    pub container_id: Option<String>,
    pub first_item: i64,
    pub item_count: i64,
    pub source_bytes: i64,
    pub payload_bytes: i64,
    pub encoding: &'static str,
    pub payload: Vec<u8>,
}

struct PlannedPacket {
    id: String,
    container: String,
    first_item: i64,
    item_count: i64,
    source_bytes: i64,
    elements: i64,
    html: String,
}

/// PHP `DomHtmlChunkPlanner::plan()`: splits only complete, explicitly marked direct children.
///
/// # Errors
///
/// The PHP `DomainException` message.
fn plan(html: &str, settings: &Settings) -> Result<Vec<PlannedPacket>, String> {
    let container_attr = settings.container_attribute.as_str();
    let item_attr = settings.item_attribute.as_str();
    let target = settings.max_packet_bytes.max(1);
    let hard = settings.hard_packet_bytes.max(1);
    let max_elements = settings.max_packet_elements.max(1);
    let per_packet = settings.items_per_packet.max(1);
    let max_packets = settings.max_packets.max(1);
    if target > hard {
        return Err("Chunk target bytes cannot exceed hard packet bytes.".into());
    }
    let source = analyze(html, container_attr, item_attr);
    for (name, value, limit) in [
        ("max_source_bytes", source.source_bytes, settings.hard_max_source_bytes),
        ("max_elements", source.elements, settings.hard_max_elements),
        ("max_nodes", source.nodes, settings.hard_max_nodes),
    ] {
        if value > limit.max(1) {
            return Err(format!("DOM source exceeds {name}."));
        }
    }

    let document = parse(html);
    let mut packets = Vec::new();
    let mut container_ids: Vec<String> = Vec::new();
    let mut packet_count = 0;
    for container in document.root_element().descendants().filter_map(ElementRef::wrap) {
        if container.value().attr(container_attr).is_none() || container == document.root_element() {
            continue;
        }
        if container
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|a| a.value().attr(container_attr).is_some())
        {
            return Err("Nested chunk containers are not supported.".into());
        }
        let raw_id = container.value().attr(container_attr).unwrap_or_default().trim();
        let id = if raw_id.is_empty() {
            format!("container-{}", container_ids.len() + 1)
        } else {
            raw_id.to_owned()
        };
        if container_ids.contains(&id) {
            return Err(format!("Duplicate chunk container id: {id}."));
        }
        container_ids.push(id.clone());

        let mut items = Vec::new();
        for child in container.children() {
            match child.value() {
                Node::Text(text) if text.trim().is_empty() => {}
                Node::Element(element) if element.attr(item_attr).is_some() => {
                    if element.attr(container_attr).is_some() {
                        return Err("Nested chunk containers are not supported.".into());
                    }
                    items.push(ElementRef::wrap(child).ok_or("Unable to serialize chunk item.")?);
                }
                _ => return Err("Chunk containers may contain only marked item elements and whitespace.".into()),
            }
        }
        if items.is_empty() {
            return Err(format!("Chunk container {id} has no marked items."));
        }

        let mut current: Option<PlannedPacket> = None;
        for (index, item) in items.iter().enumerate() {
            let item_html = minify(&item.html());
            let metrics = analyze(&item_html, container_attr, item_attr);
            if metrics.source_bytes > hard {
                return Err(format!("Chunk item {index} in {id} exceeds hard packet bytes."));
            }
            if metrics.elements > max_elements {
                return Err(format!("Chunk item {index} in {id} exceeds packet element limit."));
            }
            let starts_new = current.as_ref().is_none_or(|p| {
                p.item_count >= per_packet
                    || target < p.source_bytes + metrics.source_bytes
                    || max_elements < p.elements + metrics.elements
            });
            if starts_new {
                if let Some(done) = current.take() {
                    packets.push(done);
                }
                packet_count += 1;
                if packet_count > max_packets {
                    return Err("Chunk plan exceeds packet count limit.".into());
                }
                current = Some(PlannedPacket {
                    id: format!("packet-{packet_count}"),
                    container: id.clone(),
                    first_item: index as i64,
                    item_count: 0,
                    source_bytes: 0,
                    elements: 0,
                    html: String::new(),
                });
            }
            if let Some(packet) = current.as_mut() {
                packet.item_count += 1;
                packet.source_bytes += metrics.source_bytes;
                packet.elements += metrics.elements;
                packet.html.push_str(&item_html);
            }
        }
        packets.extend(current);
    }
    if container_ids.is_empty() {
        return Err("No explicit DOM chunk container found.".into());
    }
    Ok(packets)
}

/// RFC 1952 gzip around miniz_oxide's raw deflate (PHP `gzencode($payload, $level)`).
#[must_use]
pub fn gzip(data: &[u8], level: u8) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    out.extend(miniz_oxide::deflate::compress_to_vec(data, level));
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// CRC-32 (IEEE), as PHP `crc32()` / `hash('crc32b')`.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 == 1 {
                    0xEDB8_8320 ^ (value >> 1)
                } else {
                    value >> 1
                };
            }
            *slot = value;
        }
        table
    });
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc = table[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// PHP `DomTransportCompressor::compress()`.
fn compress(payload: &str, settings: &Settings) -> (Vec<u8>, &'static str) {
    if settings.compression == "none" || payload.len() < settings.min_bytes {
        return (payload.as_bytes().to_vec(), "identity");
    }
    let compressed = gzip(payload.as_bytes(), settings.gzip_level.min(9));
    if compressed.len() >= payload.len() {
        (payload.as_bytes().to_vec(), "identity")
    } else {
        (compressed, "gzip")
    }
}

fn compressed_packet(
    html: &str,
    id: String,
    container: Option<String>,
    first: i64,
    count: i64,
    settings: &Settings,
) -> Packet {
    let (payload, encoding) = compress(html, settings);
    Packet {
        id,
        container_id: container,
        first_item: first,
        item_count: count,
        source_bytes: html.len() as i64,
        payload_bytes: payload.len() as i64,
        encoding,
        payload,
    }
}

/// PHP `DomTransport::prepare()`: the decision and its packets.
///
/// # Errors
///
/// The chunk planner's refusal (PHP throws).
pub fn prepare(html: &str, settings: &Settings) -> Result<(Decision, Vec<Packet>), String> {
    let (decision, _, _) = evaluate(html, settings);
    let packets = match decision {
        Decision::Passthrough => vec![Packet {
            id: "packet-1".into(),
            container_id: None,
            first_item: 0,
            item_count: 1,
            source_bytes: html.len() as i64,
            payload_bytes: html.len() as i64,
            encoding: "identity",
            payload: html.as_bytes().to_vec(),
        }],
        Decision::InlineHtml => vec![compressed_packet(
            &minify(html),
            "packet-1".into(),
            None,
            0,
            1,
            settings,
        )],
        Decision::MarkedChunks => plan(html, settings)?
            .into_iter()
            .map(|p| compressed_packet(&p.html, p.id, Some(p.container), p.first_item, p.item_count, settings))
            .collect(),
        Decision::VirtualizationRequired | Decision::Rejected => Vec::new(),
    };
    Ok((decision, packets))
}

/* MessagePack ------------------------------------------------------------------------------------ */

/// A MessagePack value (what rybakit/msgpack packs PHP values as).
#[derive(Clone, Debug)]
pub enum Mp {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Bin(Vec<u8>),
    Array(Vec<Mp>),
    Map(Vec<(Mp, Mp)>),
}

impl Mp {
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Nil => out.push(0xc0),
            Self::Bool(b) => out.push(if *b { 0xc3 } else { 0xc2 }),
            Self::Int(n) => {
                let n = *n;
                if (0..=0x7f).contains(&n) {
                    out.push(n as u8);
                } else if (-32..0).contains(&n) {
                    out.push(n as i8 as u8);
                } else if n >= 0 {
                    if n <= 0xff {
                        out.extend([0xcc, n as u8]);
                    } else if n <= 0xffff {
                        out.push(0xcd);
                        out.extend((n as u16).to_be_bytes());
                    } else if n <= 0xffff_ffff {
                        out.push(0xce);
                        out.extend((n as u32).to_be_bytes());
                    } else {
                        out.push(0xcf);
                        out.extend((n as u64).to_be_bytes());
                    }
                } else if n >= -0x80 {
                    out.extend([0xd0, n as i8 as u8]);
                } else if n >= -0x8000 {
                    out.push(0xd1);
                    out.extend((n as i16).to_be_bytes());
                } else if n >= -0x8000_0000 {
                    out.push(0xd2);
                    out.extend((n as i32).to_be_bytes());
                } else {
                    out.push(0xd3);
                    out.extend(n.to_be_bytes());
                }
            }
            Self::Float(f) => {
                out.push(0xcb);
                out.extend(f.to_be_bytes());
            }
            Self::Str(s) => {
                let len = s.len();
                if len <= 31 {
                    out.push(0xa0 | len as u8);
                } else if len <= 0xff {
                    out.extend([0xd9, len as u8]);
                } else if len <= 0xffff {
                    out.push(0xda);
                    out.extend((len as u16).to_be_bytes());
                } else {
                    out.push(0xdb);
                    out.extend((len as u32).to_be_bytes());
                }
                out.extend(s.as_bytes());
            }
            Self::Bin(b) => {
                let len = b.len();
                if len <= 0xff {
                    out.extend([0xc4, len as u8]);
                } else if len <= 0xffff {
                    out.push(0xc5);
                    out.extend((len as u16).to_be_bytes());
                } else {
                    out.push(0xc6);
                    out.extend((len as u32).to_be_bytes());
                }
                out.extend(b);
            }
            Self::Array(items) => {
                let len = items.len();
                if len <= 15 {
                    out.push(0x90 | len as u8);
                } else if len <= 0xffff {
                    out.push(0xdc);
                    out.extend((len as u16).to_be_bytes());
                } else {
                    out.push(0xdd);
                    out.extend((len as u32).to_be_bytes());
                }
                for item in items {
                    item.write(out);
                }
            }
            Self::Map(entries) => {
                let len = entries.len();
                if len <= 15 {
                    out.push(0x80 | len as u8);
                } else if len <= 0xffff {
                    out.push(0xde);
                    out.extend((len as u16).to_be_bytes());
                } else {
                    out.push(0xdf);
                    out.extend((len as u32).to_be_bytes());
                }
                for (key, value) in entries {
                    key.write(out);
                    value.write(out);
                }
            }
        }
    }
}

/* Codec ---------------------------------------------------------------------------------------- */

const VERSION: i64 = 1;
const ELEMENT: i64 = 0;
const TEXT: i64 = 1;
const COMMENT: i64 = 2;
const POINTER: i64 = 3;
const HTML_NS: i64 = 0;
const SVG_NS: i64 = 1;

/// A flat-stream token: an int (marker, count, dictionary id) or a string.
#[derive(Clone, Debug)]
pub enum Token {
    Int(i64),
    Str(String),
}

impl Token {
    fn mp(&self) -> Mp {
        match self {
            Self::Int(n) => Mp::Int(*n),
            Self::Str(s) => Mp::Str(s.clone()),
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::Int(n) => json!(n),
            Self::Str(s) => json!(s),
        }
    }
}

struct Dictionary {
    fingerprint: String,
    tags: Vec<String>,
    attributes: Vec<String>,
}

/// `resources/js/domTransport/dictionary.json`, the same file the browser imports.
fn dictionary() -> &'static Dictionary {
    static DICTIONARY: OnceLock<Dictionary> = OnceLock::new();
    DICTIONARY.get_or_init(|| {
        let raw: Value =
            serde_json::from_str(include_str!("../resources/js/domTransport/dictionary.json")).unwrap_or_default();
        let list = |key: &str| {
            raw[key]
                .as_array()
                .map(|items| items.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default()
        };
        Dictionary {
            fingerprint: raw["fingerprint"].as_str().unwrap_or_default().to_owned(),
            tags: list("tags"),
            attributes: list("attributes"),
        }
    })
}

/// Exact match first, then case-insensitive, else the name itself.
fn token(list: &[String], name: &str, use_dictionary: bool) -> Token {
    if !use_dictionary {
        return Token::Str(name.to_owned());
    }
    list.iter()
        .position(|entry| entry == name)
        .or_else(|| list.iter().position(|entry| entry.eq_ignore_ascii_case(name)))
        .map_or_else(|| Token::Str(name.to_owned()), |id| Token::Int(id as i64))
}

/// PHP `DomTransportCodec::flatNodes()`; `limits` = (max depth, max nodes) for chunking.
fn flat_nodes<'a>(
    nodes: &[ego_tree::NodeRef<'a, Node>],
    use_dictionary: bool,
    limits: Option<(usize, usize)>,
    pending: &mut Vec<(String, ego_tree::NodeRef<'a, Node>, i64)>,
    next_chunk: &mut usize,
    root_namespace: i64,
) -> Vec<Token> {
    let dictionary = dictionary();
    let mut flat = vec![
        Token::Int(VERSION),
        Token::Int(nodes.len() as i64),
        Token::Int(root_namespace),
    ];
    let mut stack: Vec<(ego_tree::NodeRef<'a, Node>, usize, i64)> =
        nodes.iter().rev().map(|n| (*n, 0, root_namespace)).collect();
    let mut encoded = 0;
    while let Some((node, depth, parent_ns)) = stack.pop() {
        if let Some((max_depth, max_nodes)) = limits
            && depth > 0
            && (depth >= max_depth || encoded >= max_nodes)
        {
            let id = format!("c{next_chunk}");
            *next_chunk += 1;
            flat.push(Token::Int(POINTER));
            flat.push(Token::Str(id.clone()));
            pending.push((id, node, parent_ns));
            continue;
        }
        encoded += 1;
        match node.value() {
            Node::Text(text) => {
                flat.push(Token::Int(TEXT));
                flat.push(Token::Str(text.text.to_string()));
            }
            Node::Comment(comment) => {
                flat.push(Token::Int(COMMENT));
                flat.push(Token::Str(comment.comment.to_string()));
            }
            Node::Element(element) => {
                let name = element.name();
                let lower = name.to_ascii_lowercase();
                let namespace = if lower == "svg" || parent_ns == SVG_NS {
                    SVG_NS
                } else {
                    HTML_NS
                };
                let child_ns = if lower == "foreignobject" { HTML_NS } else { namespace };
                flat.push(Token::Int(ELEMENT));
                flat.push(token(&dictionary.tags, name, use_dictionary));
                flat.push(Token::Int(element.attrs.len() as i64));
                for (attr, value) in element.attrs() {
                    flat.push(token(&dictionary.attributes, attr, use_dictionary));
                    flat.push(Token::Str(value.to_owned()));
                }
                let children: Vec<_> = node.children().collect();
                flat.push(Token::Int(children.len() as i64));
                for child in children.into_iter().rev() {
                    stack.push((child, depth + 1, child_ns));
                }
            }
            _ => {}
        }
    }
    flat
}

fn top_nodes(document: &Html) -> Vec<ego_tree::NodeRef<'_, Node>> {
    document.root_element().children().collect()
}

/// PHP `flat()`.
#[must_use]
pub fn flat(html: &str, use_dictionary: bool) -> Vec<Token> {
    let document = parse(html);
    flat_nodes(
        &top_nodes(&document),
        use_dictionary,
        None,
        &mut Vec::new(),
        &mut 1,
        HTML_NS,
    )
}

/// PHP `dictionaryPayload()` as MessagePack.
#[must_use]
pub fn dictionary_payload(html: &str) -> Mp {
    Mp::Map(vec![
        (Mp::Str("version".into()), Mp::Int(VERSION)),
        (Mp::Str("dictionary".into()), Mp::Str(dictionary().fingerprint.clone())),
        (
            Mp::Str("flat".into()),
            Mp::Array(flat(html, true).iter().map(Token::mp).collect()),
        ),
    ])
}

/// PHP `chunked()` (depth 8, 256 nodes, dictionary) as MessagePack; also the chunk count.
#[must_use]
pub fn chunked(html: &str) -> (Mp, usize) {
    let document = parse(html);
    let mut pending = Vec::new();
    let mut next = 1;
    let entry = flat_nodes(
        &top_nodes(&document),
        true,
        Some((8, 256)),
        &mut pending,
        &mut next,
        HTML_NS,
    );
    let mut chunks = Vec::new();
    while !pending.is_empty() {
        let (id, node, namespace) = pending.remove(0);
        let flat = flat_nodes(&[node], true, Some((8, 256)), &mut pending, &mut next, namespace);
        chunks.push((Mp::Str(id), Mp::Array(flat.iter().map(Token::mp).collect())));
    }
    let count = chunks.len();
    // PHP 空陣列是 list：沒有 chunk 時打包成空 array 而不是空 map
    let chunks = if chunks.is_empty() {
        Mp::Array(Vec::new())
    } else {
        Mp::Map(chunks)
    };
    (
        Mp::Map(vec![
            (Mp::Str("version".into()), Mp::Int(VERSION)),
            (Mp::Str("dictionary".into()), Mp::Str(dictionary().fingerprint.clone())),
            (
                Mp::Str("entry".into()),
                Mp::Array(entry.iter().map(Token::mp).collect()),
            ),
            (Mp::Str("chunks".into()), chunks),
        ]),
        count,
    )
}

/* Benchmark -------------------------------------------------------------------------------------- */

pub const CASES: [&str; 12] = [
    "blade-form",
    "1k",
    "10k",
    "50k",
    "250k",
    "1mb-warehouse",
    "5mb-warehouse",
    "10mb-warehouse",
    "deep-80",
    "wide-table",
    "attribute-heavy",
    "text-heavy",
];

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// PHP `htmlForCase()`; `blade_form` is the rendered `partials/test/spec1/form` view.
#[must_use]
pub fn html_for_case(case: &str, blade_form: impl FnOnce() -> String) -> String {
    match case {
        "blade-form" => blade_form(),
        "1k" => sized_html(1_024),
        "10k" => sized_html(10_240),
        "50k" => sized_html(51_200),
        "250k" => sized_html(256_000),
        "1mb-warehouse" => warehouse_html(1_048_576),
        "5mb-warehouse" => warehouse_html(5_242_880),
        "10mb-warehouse" => warehouse_html(10_485_760),
        "deep-80" => format!(
            "{}deep leaf{}",
            "<section class=\"depth\" data-state-bind=\"level\">".repeat(80),
            "</section>".repeat(80)
        ),
        "wide-table" => format!(
            "<table><tbody>{}</tbody></table>",
            "<tr data-key=\"sku-42\"><td>SKU-42</td><td class=\"number\">128</td><td><input name=\"quantity\" value=\"3\" required></td></tr>".repeat(250)
        ),
        "attribute-heavy" => "<input class=\"field compact\" type=\"text\" name=\"sku\" value=\"ABC-001\" placeholder=\"Search SKU\" data-linker=\"inventory.search\" data-linker-args=\"keyword\" data-state-bind=\"keyword\" aria-label=\"Product search\" autocomplete=\"off\">".repeat(250),
        _ => "<p>Warehouse transfer explanation: 中文內容 must retain spaces, escaping &amp; semantic text boundaries.</p>".repeat(500),
    }
}

fn sized_html(target: usize) -> String {
    let row = "<div class=\"stock-row flex gap-2\" data-key=\"SKU-42\"><label>SKU</label><input name=\"sku\" value=\"ABC-001\" required><span class=\"quantity\">128</span></div>";
    let html = row.repeat(target.div_ceil(row.len()));
    let cut = html[..target].rfind("</div>").map_or(0, |i| i + 6);
    html[..cut].to_owned()
}

fn warehouse_html(target: usize) -> String {
    let mut html = String::from(
        "<section class=\"warehouse-transfer-grid\" aria-label=\"Warehouse transfer requests\" data-dom-chunk-container=\"warehouse-transfers\">",
    );
    let mut index = 1usize;
    while html.len() < target {
        let source = (index % 47) + 1;
        let destination = ((index * 13) % 47) + 1;
        let sku = format!("SKU-{index:08}-{}", &sha256_hex(&format!("sku-{index}"))[..12]);
        let note = &sha256_hex(&format!("transfer-note-{index}"))[..32];
        let quantity = (index % 80) + 1;
        let max = (index % 900) + 100;
        let status = index % 5;
        html.push_str(&format!(
            "<article class=\"transfer-card grid gap-3\" data-key=\"transfer-{index}-{sku}\" data-dom-chunk-item><header><h3>Transfer request {index}</h3><span class=\"status\">draft-{status}</span></header><label>Source warehouse<select name=\"source_{index}\"><option value=\"{source}\" selected>Warehouse {source}</option></select></label><label>Destination warehouse<select name=\"destination_{index}\"><option value=\"{destination}\" selected>Warehouse {destination}</option></select></label><label>Product<input name=\"sku_{index}\" value=\"{sku}\" autocomplete=\"off\" data-linker=\"inventory.search\" data-linker-args=\"keyword\"></label><label>Quantity<input type=\"number\" name=\"quantity_{index}\" value=\"{quantity}\" min=\"1\" max=\"{max}\" required></label><p data-state-text=\"availability\">Available {max} units; batch {note}</p><button type=\"button\" data-linker=\"transfer.validate\" data-linker-args=\"source,destination,sku,quantity\">Validate request {index}</button></article>"
        ));
        index += 1;
    }
    html.push_str("</section>");
    html
}

/// PHP `browserPayloads()`: every representation the benchmark page decodes in the browser.
#[must_use]
pub fn browser_payloads(html: &str) -> Value {
    use base64::Engine;
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let plain = flat(html, false);
    let flat_json = cg_component::php::json_encode(&Value::Array(plain.iter().map(Token::json).collect()));
    let flat_packed = Mp::Array(plain.iter().map(Token::mp).collect()).pack();
    let dictionary_packed = dictionary_payload(html).pack();
    let (chunked, chunk_count) = chunked(html);
    let chunk_packed = chunked.pack();
    let minified = minify(html);
    json!({
        "sourceBytes": html.len(),
        "chunkCount": chunk_count,
        "payloadBytes": {
            "raw-html": html.len(),
            "minified-html": minified.len(),
            "flat-json": flat_json.len(),
            "flat-msgpack": flat_packed.len(),
            "dict-msgpack": dictionary_packed.len(),
            "chunk-msgpack": chunk_packed.len(),
            "chunk-progressive": chunk_packed.len(),
        },
        "rawHtml": html,
        "minifiedHtml": minified,
        "flatJson": flat_json,
        "flatMessagePack": b64(&flat_packed),
        "dictionaryMessagePack": b64(&dictionary_packed),
        "chunkMessagePack": b64(&chunk_packed),
    })
}

/* Stream frames ---------------------------------------------------------------------------------- */

/// PHP `DomTransportStreamEncoder`: four-byte network-order length + one MessagePack array.
pub mod frames {
    use super::{Mp, Packet, Settings};

    const META: i64 = 0;
    const PACKET: i64 = 1;
    const END: i64 = 2;
    const ERROR: i64 = 3;

    fn frame(payload: &Mp, settings: &Settings) -> Result<Vec<u8>, String> {
        let packed = payload.pack();
        if packed.len() as i64 > settings.max_frame_bytes.max(1) {
            return Err("DOM stream frame exceeds configured byte limit.".into());
        }
        let mut out = (packed.len() as u32).to_be_bytes().to_vec();
        out.extend(packed);
        Ok(out)
    }

    /// # Errors
    ///
    /// Invalid metadata or too many packets.
    pub fn meta(
        request: &str,
        total_items: i64,
        packets: i64,
        algorithm: &str,
        settings: &Settings,
    ) -> Result<Vec<u8>, String> {
        if request.is_empty() || algorithm.is_empty() || total_items < 0 || packets < 0 {
            return Err("DOM stream metadata is invalid.".into());
        }
        if packets > settings.max_packets.max(1) {
            return Err("DOM stream packet count exceeds configured limit.".into());
        }
        frame(
            &Mp::Array(vec![
                Mp::Int(META),
                Mp::Int(settings.stream_version.max(1)),
                Mp::Str(request.into()),
                Mp::Int(total_items),
                Mp::Int(packets),
                Mp::Str(algorithm.into()),
            ]),
            settings,
        )
    }

    /// # Errors
    ///
    /// A bad sequence, a length mismatch or an oversized packet.
    pub fn packet(packet: &Packet, sequence: i64, total: i64, settings: &Settings) -> Result<Vec<u8>, String> {
        if sequence < 0 || total < 1 || sequence >= total {
            return Err("DOM stream packet sequence is invalid.".into());
        }
        if packet.payload.len() as i64 != packet.payload_bytes {
            return Err("DOM stream packet payload length mismatch.".into());
        }
        if packet.source_bytes > settings.hard_packet_bytes.max(1) {
            return Err("Decoded DOM stream packet exceeds configured byte limit.".into());
        }
        frame(
            &Mp::Array(vec![
                Mp::Int(PACKET),
                Mp::Int(sequence),
                Mp::Int(total),
                packet.container_id.clone().map_or(Mp::Nil, Mp::Str),
                Mp::Int(packet.first_item),
                Mp::Int(packet.item_count),
                Mp::Str(packet.encoding.into()),
                Mp::Int(packet.source_bytes),
                Mp::Int(packet.payload_bytes),
                Mp::Bin(packet.payload.clone()),
            ]),
            settings,
        )
    }

    /// # Errors
    ///
    /// Never in practice (the frame is tiny).
    pub fn end(received: i64, checksum: &str, elapsed_ms: f64, settings: &Settings) -> Result<Vec<u8>, String> {
        frame(
            &Mp::Array(vec![
                Mp::Int(END),
                Mp::Int(received),
                Mp::Str(checksum.into()),
                Mp::Float(cg_component::php::round(elapsed_ms, 3)),
            ]),
            settings,
        )
    }

    /// # Errors
    ///
    /// Never in practice (the frame is tiny).
    pub fn error(request: &str, message: &str, settings: &Settings) -> Result<Vec<u8>, String> {
        frame(
            &Mp::Array(vec![Mp::Int(ERROR), Mp::Str(request.into()), Mp::Str(message.into())]),
            settings,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minifier_keeps_attribute_values_and_protected_blocks() {
        assert_eq!(
            minify("  <input value=\"a  b\">\n  <span>a</span>   <span>b</span>\n<pre>  x\n y</pre> "),
            "<input value=\"a  b\"> <span>a</span> <span>b</span> <pre>  x\n y</pre>"
        );
        assert_eq!(minify("<textarea>  keep  </textarea>"), "<textarea>  keep  </textarea>");
    }

    #[test]
    fn crc32_matches_php() {
        // PHP: crc32('hello') === 907060870
        assert_eq!(crc32(b"hello"), 907_060_870);
    }

    #[test]
    fn gzip_round_trips() {
        let data = "<p>hello</p>".repeat(200);
        let packed = gzip(data.as_bytes(), 6);
        assert_eq!(&packed[..2], &[0x1f, 0x8b]);
        let inflated = miniz_oxide::inflate::decompress_to_vec(&packed[10..packed.len() - 8]).unwrap();
        assert_eq!(inflated, data.as_bytes());
    }

    #[test]
    fn flat_encodes_like_php() {
        let tokens: Vec<Value> = flat("<p class=\"a\">x</p>", false).iter().map(Token::json).collect();
        assert_eq!(json!(tokens), json!([1, 1, 0, 0, "p", 1, "class", "a", 1, 1, "x"]));
    }

    #[test]
    fn marked_chunks_split_items() {
        let settings = Settings {
            enabled: true,
            inline_max_bytes: 1,
            inline_max_elements: 1,
            inline_max_nodes: 1,
            inline_max_depth: 1,
            items_per_packet: 2,
            ..Settings::default()
        };
        let html = "<section data-dom-chunk-container=\"list\"><article data-dom-chunk-item>1</article> <article data-dom-chunk-item>2</article><article data-dom-chunk-item>3</article></section>";
        let (decision, packets) = prepare(html, &settings).unwrap();
        assert_eq!(decision, Decision::MarkedChunks);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[1].first_item, 2);
        assert_eq!(
            String::from_utf8(packets[0].payload.clone()).unwrap(),
            "<article data-dom-chunk-item=\"\">1</article><article data-dom-chunk-item=\"\">2</article>"
        );
    }

    #[test]
    fn messagepack_ints_and_strings() {
        assert_eq!(
            Mp::Array(vec![Mp::Int(1), Mp::Int(-1), Mp::Int(300), Mp::Str("a".into())]).pack(),
            vec![0x94, 0x01, 0xff, 0xcd, 0x01, 0x2c, 0xa1, b'a']
        );
    }
}
