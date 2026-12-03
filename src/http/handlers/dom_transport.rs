//! PHP `DomTransportBenchmarkController` and `DomTransportPosController`: the DOM transport
//! benchmark page and the POS demo with its binary catalog stream. Local development only.

use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use crate::demo::pos;
use crate::dom_transport::{self, Decision, Settings, frames};

fn guard() -> laravel::Result<()> {
    laravel::abort_unless(laravel::config().app.debug, 404)
}

/// `1,234` (PHP `number_format`).
fn number(value: i64) -> String {
    cg_component::php::number_format(value as f64, 0, ".", ",")
}

#[laravel::query]
pub struct BenchmarkQuery {
    case: Option<String>,
}

/// GET /test/dom-transport-benchmark
pub async fn benchmark(Query(query): Query<BenchmarkQuery>) -> laravel::Result<View> {
    guard()?;
    let case = query
        .case
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "blade-form".to_owned());
    laravel::abort_unless(dom_transport::CASES.contains(&case.as_str()), 404)?;
    let html = dom_transport::html_for_case(&case, || {
        view("partials.test.spec1.form", data! {})
            .render()
            .map(|html| html.as_str().to_owned())
            .unwrap_or_default()
    });
    let mut payloads = dom_transport::browser_payloads(&html);
    payloads["caseName"] = json!(case);
    let (decision, metrics, reasons) = dom_transport::evaluate(&html, &Settings::configured());
    let formats = [
        ("raw-html", "Raw HTML"),
        ("minified-html", "Minified HTML"),
        ("flat-json", "Flat JSON"),
        ("flat-msgpack", "Flat MessagePack"),
        ("dict-msgpack", "Dictionary MessagePack"),
        ("chunk-msgpack", "Chunk MessagePack"),
        ("chunk-progressive", "Chunk Progressive"),
    ];
    Ok(view(
        "pages.test.dom-transport-benchmark",
        data! {
            case => case.clone(),
            cases => dom_transport::CASES.to_vec(),
            formats => formats.iter().map(|(k, l)| json!({ "key": k, "label": l })).collect::<Vec<_>>(),
            source_bytes => number(payloads["sourceBytes"].as_i64().unwrap_or(0)),
            chunk_count => number(payloads["chunkCount"].as_i64().unwrap_or(0)),
            policy => json!({
                "decision": decision.as_str(),
                "elements": number(metrics.elements),
                "nodes": number(metrics.nodes),
                "depth": number(metrics.max_depth),
                "reasons": reasons.join(", "),
            }),
            payloads_json => cg_component::chart::script_json(&payloads),
        },
    ))
}

/// GET /test/dom-transport-pos
pub async fn pos(_: laravel::auth::Authenticated<crate::models::User>) -> laravel::Result<View> {
    let settings = Settings::configured();
    guard()?;
    laravel::abort_unless(settings.demo_enabled, 404)?;
    let stores = pos::stores().await?;
    let default = stores.first().map(|s| s.id.clone()).unwrap_or_default();
    Ok(view(
        "pages.test.dom-transport-pos",
        data! {
            warehouses => stores,
            default_warehouse => default,
            max_frame_bytes => settings.max_frame_bytes,
            max_decoded_bytes => settings.hard_packet_bytes,
            max_packets => settings.max_packets,
            max_live_items => settings.max_live_items,
            overscan_viewports => settings.overscan_viewports,
            main_thread_budget_ms => settings.main_thread_budget_ms,
        },
    ))
}

#[laravel::query]
pub struct StreamQuery {
    warehouse: Option<String>,
    q: Option<String>,
}

/// The catalog partial's view of one product (PHP does the formatting in Blade).
fn catalog_row(product: &pos::Product) -> Value {
    let badge: String = product.category.chars().take(2).collect::<String>().to_uppercase();
    json!({
        "key": product.key,
        "sku": product.sku,
        "name": product.name,
        "category": product.category,
        "unit": product.unit,
        "available": product.available,
        "available_text": number(product.available),
        "low": product.available <= 10,
        "price_cents": product.price_cents,
        "price": number((product.price_cents as f64 / 100.0).round() as i64),
        "origin": product.origin,
        "tone": product.tone,
        "badge": badge,
    })
}

/// GET /test/dom-transport-pos/stream: length-prefixed MessagePack frames
/// (`application/vnd.cg-dom-stream`), one marked-chunk packet per product group.
pub async fn stream(
    _: laravel::auth::Authenticated<crate::models::User>,
    Query(query): Query<StreamQuery>,
) -> laravel::Result<Streamed> {
    let settings = Settings::configured();
    guard()?;
    laravel::abort_unless(settings.demo_enabled, 404)?;
    // ['warehouse' => 'required|string|max:64', 'q' => 'nullable|string|max:64']
    let warehouse = query.warehouse.filter(|w| !w.trim().is_empty());
    let Some(warehouse) = warehouse.filter(|w| w.chars().count() <= 64) else {
        laravel::validation::invalid!(warehouse => "The warehouse field is required.");
    };
    let search = query.q.unwrap_or_default();
    if search.chars().count() > 64 {
        laravel::validation::invalid!(q => "The q field must not be greater than 64 characters.");
    }
    let Some(products) = pos::products(&warehouse, &search, &settings).await? else {
        laravel::validation::invalid!(warehouse => "Unknown POS warehouse.");
    };

    Ok(Streamed::channel(move |sender| async move {
        let request = laravel::str::uuid().to_string();
        let started = std::time::Instant::now();
        let per_packet = settings.demo_items_per_packet.clamp(1, 25) as usize;
        let groups: Vec<&[pos::Product]> = products.chunks(per_packet).collect();
        // 任何一步失敗都改送 error frame，不讓半截串流看起來像成功
        let frames = (|| -> Result<Vec<Vec<u8>>, String> {
            let total = groups.len() as i64;
            let mut out = vec![frames::meta(
                &request,
                products.len() as i64,
                total,
                &settings.algorithm,
                &settings,
            )?];
            let chunking = Settings {
                enabled: true,
                inline_max_bytes: 1,
                inline_max_elements: 1,
                inline_max_nodes: 1,
                inline_max_depth: 1,
                ..settings.clone()
            };
            let mut checksum_input = Vec::new();
            let mut first_item = 0i64;
            for (sequence, group) in groups.iter().enumerate() {
                let rows: Vec<Value> = group.iter().map(catalog_row).collect();
                let html = view("partials.test.dom-transport-pos.catalog", data! { products => rows })
                    .render()
                    .map_err(|e| e.to_string())?;
                let (decision, mut packets) = dom_transport::prepare(html.as_str(), &chunking)?;
                if decision != Decision::MarkedChunks || packets.len() != 1 {
                    return Err("POS product group did not produce one safe packet.".into());
                }
                let mut packet = packets.remove(0);
                packet.first_item = first_item;
                first_item += group.len() as i64;
                checksum_input.extend_from_slice(&packet.payload);
                out.push(frames::packet(&packet, sequence as i64, total, &settings)?);
            }
            let checksum = format!("{:08x}", dom_transport::crc32(&checksum_input));
            out.push(frames::end(
                total,
                &checksum,
                started.elapsed().as_secs_f64() * 1000.0,
                &settings,
            )?);
            Ok(out)
        })();
        match frames {
            Ok(frames) => {
                for frame in frames {
                    sender.send(frame).await?;
                }
            }
            Err(_) => {
                if let Ok(frame) = frames::error(&request, "Catalog stream stopped safely.", &settings) {
                    sender.send(frame).await?;
                }
            }
        }
        Ok(())
    })
    .content_type("application/vnd.cg-dom-stream")
    .with_header("Cache-Control", "no-store, private")
    .with_header("X-Content-Type-Options", "nosniff"))
}
