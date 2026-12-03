use laravel::config::Section;

#[derive(Clone, Section)]
pub struct DomTransportSettings {
    #[env("DOM_TRANSPORT_ENABLED", default = false)]
    pub enabled: bool,
    #[env("DOM_TRANSPORT_COMPRESSION", default = "gzip")]
    pub compression: String,
    #[env("DOM_TRANSPORT_GZIP_LEVEL", default = 6)]
    pub gzip_level: i64,
    #[env("DOM_TRANSPORT_COMPRESSION_MIN_BYTES", default = 1024)]
    pub compression_min_bytes: i64,
    #[env("DOM_TRANSPORT_INLINE_MAX_BYTES", default = 51200)]
    pub inline_max_bytes: i64,
    #[env("DOM_TRANSPORT_INLINE_MAX_ELEMENTS", default = 1500)]
    pub inline_max_elements: i64,
    #[env("DOM_TRANSPORT_INLINE_MAX_NODES", default = 2500)]
    pub inline_max_nodes: i64,
    #[env("DOM_TRANSPORT_INLINE_MAX_DEPTH", default = 32)]
    pub inline_max_depth: i64,
    #[env("DOM_TRANSPORT_CHUNK_TARGET_BYTES", default = 32768)]
    pub max_packet_bytes: i64,
    #[env("DOM_TRANSPORT_CHUNK_MAX_BYTES", default = 65536)]
    pub hard_packet_bytes: i64,
    #[env("DOM_TRANSPORT_CHUNK_MAX_ELEMENTS", default = 800)]
    pub max_packet_elements: i64,
    #[env("DOM_TRANSPORT_CHUNK_ITEMS", default = 25)]
    pub items_per_packet: i64,
    #[env("DOM_TRANSPORT_MAX_LIVE_ITEMS", default = 100)]
    pub max_live_items: i64,
    #[env("DOM_TRANSPORT_MAX_PACKETS", default = 100)]
    pub max_packets: i64,
    #[env("DOM_TRANSPORT_OVERSCAN_VIEWPORTS", default = 2)]
    pub overscan_viewports: i64,
    #[env("DOM_TRANSPORT_MAIN_THREAD_BUDGET_MS", default = 8)]
    pub main_thread_budget_ms: i64,
    #[env("DOM_TRANSPORT_MAX_FRAME_BYTES", default = 73728)]
    pub max_frame_bytes: i64,
    #[env("DOM_TRANSPORT_POS_DEMO_ENABLED", default = true)]
    pub demo_enabled: bool,
    #[env("DOM_TRANSPORT_POS_ITEMS", default = 240)]
    pub demo_catalog_items: i64,
    #[env("DOM_TRANSPORT_POS_ITEMS_PER_PACKET", default = 10)]
    pub demo_items_per_packet: i64,
    #[env("DOM_TRANSPORT_MAX_SOURCE_BYTES", default = 1048576)]
    pub hard_max_source_bytes: i64,
    #[env("DOM_TRANSPORT_MAX_ELEMENTS", default = 5000)]
    pub hard_max_elements: i64,
    #[env("DOM_TRANSPORT_MAX_NODES", default = 8000)]
    pub hard_max_nodes: i64,
}
