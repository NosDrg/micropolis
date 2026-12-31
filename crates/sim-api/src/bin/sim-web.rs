use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use serde::Serialize;
use sim_api::{CitySummary, Command, Session, TileKind, WorldSnapshot, CHUNK_SIZE};

#[derive(Serialize)]
struct TerrainResponse {
    width: usize,
    height: usize,
    chunk_size: usize,
    coarse_w: usize,
    coarse_h: usize,
    elevations: Vec<u8>,
    water_mask: Vec<u8>,
    water_runs: Vec<[usize; 3]>,
}

#[derive(Serialize)]
struct SnapshotResponse {
    snapshot: WorldSnapshot,
    summary: CitySummary,
}

#[derive(Serialize)]
struct CommandResponse {
    ok: bool,
    error: Option<String>,
    snapshot: WorldSnapshot,
    summary: CitySummary,
}

fn seed_starter_city(session: &mut Session) {
    let w = &mut session.world;
    let (width, height) = (w.width, w.height);
    w.funds = 2_000_000;

    let try_build = |w: &mut sim_api::World,
                     x: usize,
                     y: usize,
                     bw: u16,
                     bh: u16,
                     floors: u8,
                     kind: TileKind|
     -> bool {
        w.apply_command(Command::Build {
            x,
            y,
            w: bw,
            h: bh,
            floors,
            kind,
        })
        .is_ok()
    };

    // Place a WaterPump (6x6) adjacent to the river, with a local PowerPlant & WaterPipe to the district
    let mut pump_pos: Option<(usize, usize)> = None;
    'pump: for y in 0..height.saturating_sub(8) {
        for x in 8..width.saturating_sub(24) {
            if w.get_tile(x, y).is_some_and(|t| t.kind == TileKind::Empty)
                && y + 6 < height
                && w.get_tile(x, y + 6)
                    .is_some_and(|t| t.kind == TileKind::Water)
            {
                try_build(w, x, y, 6, 6, 1, TileKind::WaterPump);
                if w.get_tile(x, y)
                    .is_some_and(|t| t.kind == TileKind::WaterPump)
                {
                    // Power the riverbank WaterPump directly
                    if !try_build(w, x + 6, y, 12, 12, 1, TileKind::PowerPlant) {
                        try_build(w, x, y.saturating_sub(12), 12, 12, 1, TileKind::PowerPlant);
                    }
                    pump_pos = Some((x, y));
                    break 'pump;
                }
            }
        }
    }

    // Core utilities & civic services
    try_build(w, 8, 8, 12, 12, 1, TileKind::PowerPlant);
    try_build(w, 20, 8, 6, 6, 1, TileKind::Substation);
    try_build(w, 28, 8, 8, 8, 2, TileKind::School);
    try_build(w, 38, 8, 8, 8, 2, TileKind::FireStation);
    try_build(w, 48, 8, 8, 8, 2, TileKind::Hospital);
    try_build(w, 58, 8, 12, 10, 1, TileKind::Park);
    try_build(w, 26, 8, 1, 1, 1, TileKind::FireHydrant);

    // Corridors: Highway, Avenue, Road
    let corridor_len = width.saturating_sub(16).min(220) as u16;
    if corridor_len >= 48 {
        try_build(w, 8, 22, corridor_len, 12, 1, TileKind::Highway);
        try_build(w, 8, 50, corridor_len, 8, 1, TileKind::Avenue);
        try_build(w, 8, 72, corridor_len, 4, 1, TileKind::Road);
    }

    // Connect WaterPump to the main Avenue/Highway via vertical WaterPipe + WaterTower
    if let Some((px, py)) = pump_pos {
        let target_y = 58usize.min(height.saturating_sub(2));
        if py > target_y {
            try_build(w, px + 2, target_y, 1, (py - target_y) as u16, 1, TileKind::WaterPipe);
        } else if py + 6 < 22 {
            try_build(w, px + 2, py + 6, 1, (22 - (py + 6)) as u16, 1, TileKind::WaterPipe);
        }
    }
    try_build(w, 20, 16, 4, 4, 1, TileKind::WaterTower);

    // ZoneR / ZoneC / ZoneI clusters directly touching Highway (y=34) and Avenue (y=58)
    let mut x = 8usize;
    let mut idx = 0usize;
    while x + 16 < width.min(228) {
        let kind = match idx % 4 {
            0 | 1 => TileKind::ZoneR,
            2 => TileKind::ZoneC,
            _ => TileKind::ZoneI,
        };
        let floors = match kind {
            TileKind::ZoneR => (2 + (idx % 4) as u8).min(6),
            TileKind::ZoneC => (2 + (idx % 3) as u8).min(5),
            _ => 2,
        };
        try_build(w, x, 34, 12, 12, floors, kind);
        try_build(w, x, 58, 10, 10, floors, kind);
        if idx % 3 == 0 {
            try_build(w, x + 12, 34, 1, 1, 1, TileKind::FireHydrant);
        }
        x += 16;
        idx += 1;
    }

    // Connect PowerPlant (8,8..20) to Highway-side zones (y=34) via PowerLine + Substation
    try_build(w, 14, 20, 1, 2, 1, TileKind::PowerLine);
    try_build(w, 8, 46, 4, 4, 1, TileKind::Substation);

    w.step(10);
}

fn build_terrain_json(session: &Session) -> String {
    let w = &session.world;
    let (width, height) = (w.width, w.height);
    let (cw, ch) = (w.coarse.width, w.coarse.height);
    let mut elevations = vec![0u8; cw * ch];
    let mut water_mask = vec![0u8; cw * ch];

    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(height);
        for cx in 0..cw {
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(width);
            let mut sum = 0u32;
            let mut cnt = 0u32;
            let mut has_water = false;
            for y in y0..y1 {
                for x in x0..x1 {
                    let t = w.tiles[y * width + x];
                    sum += t.elevation as u32;
                    cnt += 1;
                    if t.kind == TileKind::Water {
                        has_water = true;
                    }
                }
            }
            let ci = cy * cw + cx;
            elevations[ci] = (sum / cnt.max(1)) as u8;
            water_mask[ci] = if has_water { 1 } else { 0 };
        }
    }

    // Run-length encode exact Water tiles per row [y, x_start, x_end_exclusive]
    let mut water_runs = Vec::new();
    for y in 0..height {
        let mut x = 0;
        while x < width {
            if w.tiles[y * width + x].kind == TileKind::Water {
                let x0 = x;
                while x < width && w.tiles[y * width + x].kind == TileKind::Water {
                    x += 1;
                }
                water_runs.push([y, x0, x]);
            } else {
                x += 1;
            }
        }
    }

    let resp = TerrainResponse {
        width,
        height,
        chunk_size: CHUNK_SIZE,
        coarse_w: cw,
        coarse_h: ch,
        elevations,
        water_mask,
        water_runs,
    };
    serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string())
}

#[derive(Serialize)]
struct ErrorResponse {
    ok: bool,
    error: String,
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    write_response_with_extra(stream, status, content_type, "", body);
}

fn write_response_with_extra(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &str,
    body: &[u8],
) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 65_536 {
            return None;
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_str.lines();
    let first_line = lines.next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }

    const MAX_BODY_BYTES: usize = 128 * 1024 * 1024;
    if content_length > MAX_BODY_BYTES {
        return None;
    }

    let mut body = Vec::with_capacity(content_length.min(16 * 1024 * 1024));
    body.extend_from_slice(&buf[header_end..]);
    let mut read_buf = [0u8; 65_536];
    while body.len() < content_length {
        let to_read = (content_length - body.len()).min(read_buf.len());
        let n = stream.read(&mut read_buf[..to_read]).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&read_buf[..n]);
    }
    body.truncate(content_length);
    let body_str = String::from_utf8_lossy(&body).to_string();
    Some((method, path, body_str))
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut width: usize = 256;
    let mut height: usize = 256;
    let mut seed: u64 = 42;
    let mut port: u16 = 8080;
    let mut empty = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--width" => {
                i += 1;
                width = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .expect("--width requires usize");
            }
            "--height" => {
                i += 1;
                height = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .expect("--height requires usize");
            }
            "--seed" => {
                i += 1;
                seed = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .expect("--seed requires u64");
            }
            "--port" => {
                i += 1;
                port = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .expect("--port requires u16");
            }
            "--empty" => {
                empty = true;
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let mut session = Session::with_terrain(width, height, seed);
    if !empty {
        seed_starter_city(&mut session);
    }

    let mut terrain_json = build_terrain_json(&session);
    let index_html = include_str!("../../../../web/index.html");

    let listener =
        TcpListener::bind(("127.0.0.1", port)).expect("failed to bind 127.0.0.1:<port>");
    println!("Listening on http://127.0.0.1:{port}");

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let Some((method, path, body)) = read_http_request(&mut stream) else {
            continue;
        };
        let (route, query) = path.split_once('?').unwrap_or((path.as_str(), ""));
        match (method.as_str(), route) {
            ("GET", "/") | ("GET", "/index.html") => {
                write_response(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    index_html.as_bytes(),
                );
            }
            ("GET", "/api/terrain") => {
                write_response(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    terrain_json.as_bytes(),
                );
            }
            ("GET", "/api/snapshot") => {
                let resp = SnapshotResponse {
                    snapshot: session.get_snapshot(),
                    summary: session.get_summary(),
                };
                let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string());
                write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
            }
            ("GET", "/api/summary") => {
                let json = serde_json::to_string(&session.get_summary())
                    .unwrap_or_else(|_| "{}".to_string());
                write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
            }
            ("GET", "/api/building") => {
                let Some(id_str) = query_param(query, "id") else {
                    let json = serde_json::to_string(&ErrorResponse {
                        ok: false,
                        error: "missing id query parameter".to_string(),
                    })
                    .unwrap();
                    write_response(&mut stream, "400 Bad Request", "application/json", json.as_bytes());
                    continue;
                };
                let Ok(id) = id_str.parse::<u32>() else {
                    let json = serde_json::to_string(&ErrorResponse {
                        ok: false,
                        error: "invalid building id".to_string(),
                    })
                    .unwrap();
                    write_response(&mut stream, "400 Bad Request", "application/json", json.as_bytes());
                    continue;
                };
                match session.building_diagnostics(id) {
                    Some(diag) => {
                        let json = serde_json::to_string(&diag).unwrap_or_else(|_| "{}".to_string());
                        write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
                    }
                    None => {
                        let json = serde_json::to_string(&ErrorResponse {
                            ok: false,
                            error: format!("building {id} not found"),
                        })
                        .unwrap();
                        write_response(&mut stream, "404 Not Found", "application/json", json.as_bytes());
                    }
                }
            }
            ("GET", "/api/overlay") => {
                let layer = query_param(query, "layer").unwrap_or("");
                match session.overlay_data(layer) {
                    Some(data) => {
                        let json = serde_json::to_string(&data).unwrap_or_else(|_| "{}".to_string());
                        write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
                    }
                    None => {
                        let json = serde_json::to_string(&ErrorResponse {
                            ok: false,
                            error: format!("unknown overlay layer: {layer}"),
                        })
                        .unwrap();
                        write_response(&mut stream, "400 Bad Request", "application/json", json.as_bytes());
                    }
                }
            }
            ("GET", "/api/save") => match session.to_json() {
                Ok(json) => {
                    let disp = format!(
                        "Content-Disposition: attachment; filename=\"micropolis-v3-tick-{}.json\"\r\n",
                        session.world.tick
                    );
                    write_response_with_extra(
                        &mut stream,
                        "200 OK",
                        "application/json; charset=utf-8",
                        &disp,
                        json.as_bytes(),
                    );
                }
                Err(e) => {
                    let json = serde_json::to_string(&ErrorResponse { ok: false, error: e })
                        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"save failed\"}".to_string());
                    write_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "application/json",
                        json.as_bytes(),
                    );
                }
            },
            ("POST", "/api/load") => match Session::from_json(&body) {
                Ok(new_session) => {
                    session = new_session;
                    terrain_json = build_terrain_json(&session);
                    let resp = CommandResponse {
                        ok: true,
                        error: None,
                        snapshot: session.get_snapshot(),
                        summary: session.get_summary(),
                    };
                    let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string());
                    write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
                }
                Err(e) => {
                    let json = serde_json::to_string(&ErrorResponse { ok: false, error: e })
                        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"invalid save\"}".to_string());
                    write_response(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        json.as_bytes(),
                    );
                }
            },
            ("POST", "/api/command") => {
                let (ok, error) = match session.apply_json_command(&body) {
                    Ok(_) => (true, None),
                    Err(e) => (false, Some(e)),
                };
                let resp = CommandResponse {
                    ok,
                    error,
                    snapshot: session.get_snapshot(),
                    summary: session.get_summary(),
                };
                let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string());
                write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
            }
            ("GET", r) if r.starts_with("/assets/") => {
                let rel = &r["/assets/".len()..];
                if rel.is_empty()
                    || rel.starts_with('/')
                    || rel.contains("..")
                    || rel.contains('\\')
                    || rel.contains('\0')
                {
                    write_response(&mut stream, "400 Bad Request", "text/plain", b"Invalid asset path");
                    continue;
                }
                let file_path = std::path::Path::new("web/assets").join(rel);
                match std::fs::read(&file_path) {
                    Ok(bytes) => {
                        let content_type = if rel.ends_with(".glb") {
                            "model/gltf-binary"
                        } else if rel.ends_with(".png") {
                            "image/png"
                        } else {
                            "application/octet-stream"
                        };
                        write_response_with_extra(
                            &mut stream,
                            "200 OK",
                            content_type,
                            "Cache-Control: public, max-age=3600\r\n",
                            &bytes,
                        );
                    }
                    Err(_) => {
                        write_response(&mut stream, "404 Not Found", "text/plain", b"Asset Not Found");
                    }
                }
            }
            _ => {
                write_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
            }
        }
    }
}
