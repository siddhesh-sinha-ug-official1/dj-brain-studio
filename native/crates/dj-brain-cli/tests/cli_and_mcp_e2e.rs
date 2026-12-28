//! End-to-end integration tests for the compiled `dj-brain` CLI and stdio MCP server
//! using synthetic WAV fixtures generated in a temporary directory.

use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

fn write_synth_wav(path: &Path, sr: u32, secs: f32, freq_hz: f32, bpm: f32) {
    let spec = WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut w = WavWriter::create(path, spec).unwrap();
    let total = (sr as f32 * secs) as usize;
    let beat_samples = (sr as f32 * 60.0 / bpm) as usize;
    for i in 0..total {
        let t = i as f32 / sr as f32;
        let beat_pos = (i % beat_samples.max(1)) as f32 / beat_samples.max(1) as f32;
        let kick = (-beat_pos * 18.0).exp() * (std::f32::consts::TAU * 55.0 * t).sin() * 0.6;
        let tone = (std::f32::consts::TAU * freq_hz * t).sin() * 0.25;
        let s = ((kick + tone).clamp(-0.98, 0.98) * 32767.0) as i16;
        w.write_sample(s).unwrap();
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
fn cli_and_mcp_stdio_end_to_end() {
    let bin = env!("CARGO_BIN_EXE_dj-brain");
    let root = std::env::temp_dir().join(format!("djbrain-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let lib = root.join("music");
    std::fs::create_dir_all(&lib).unwrap();
    let db = root.join("studio.db");
    let wav_a = lib.join("alpha.wav");
    let wav_b = lib.join("beta.wav");
    write_synth_wav(&wav_a, 44100, 6.0, 220.0, 126.0);
    write_synth_wav(&wav_b, 44100, 6.0, 261.63, 128.0);

    // 1. CLI probe
    let out = Command::new(bin)
        .args(["probe", "--db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "probe failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("DJ Brain Studio v1.0.0"));

    // 2. CLI scan
    let out = Command::new(bin)
        .args(["scan", lib.to_str().unwrap(), "--db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "scan failed: {}", String::from_utf8_lossy(&out.stderr));
    let scan_val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(scan_val["total_found"], 2);
    assert_eq!(scan_val["errors"], 0);

    // 3. CLI dna & architect
    let out = Command::new(bin)
        .args(["dna", "--db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let dna: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(dna["total_tracks"], 2);

    let proj_path = root.join("set.json");
    let out = Command::new(bin)
        .args([
            "architect",
            "--db",
            db.to_str().unwrap(),
            "--minutes",
            "5",
            "--archetype",
            "balanced",
            "--out",
            proj_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(proj_path.is_file());

    // 4. CLI audition & render
    let out = Command::new(bin)
        .args([
            "audition",
            "--track-a",
            wav_a.to_str().unwrap(),
            "--track-b",
            wav_b.to_str().unwrap(),
            "--bars",
            "4",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "audition failed: {}", String::from_utf8_lossy(&out.stderr));

    let mix_wav = root.join("mix.wav");
    let out = Command::new(bin)
        .args([
            "render",
            "--project",
            proj_path.to_str().unwrap(),
            "--library",
            lib.to_str().unwrap(),
            "--out",
            mix_wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "render failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(mix_wav.is_file() && std::fs::metadata(&mix_wav).unwrap().len() > 1000);

    // 5. CLI exports (xml, m3u8, hiby, csv, xlsx) + verify
    let xml_p = root.join("lib.xml");
    let m3u_p = root.join("lib.m3u8");
    let hiby_p = root.join("hiby.m3u");
    let csv_p = root.join("lib.csv");
    let xlsx_p = root.join("lib.xlsx");
    for (fmt, target) in [
        ("rekordbox-xml", &xml_p),
        ("m3u8", &m3u_p),
        ("hiby", &hiby_p),
        ("csv", &csv_p),
        ("xlsx", &xlsx_p),
    ] {
        let out = Command::new(bin)
            .args([
                "export",
                "--format",
                fmt,
                "--db",
                db.to_str().unwrap(),
                "--out",
                target.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "export {fmt} failed: {}", String::from_utf8_lossy(&out.stderr));
        assert!(target.is_file());
    }

    let out = Command::new(bin)
        .args([
            "verify",
            "--db",
            db.to_str().unwrap(),
            "--project",
            proj_path.to_str().unwrap(),
            "--hiby",
            hiby_p.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "verify failed: {}", String::from_utf8_lossy(&out.stdout));

    // 6. MCP stdio end-to-end JSON-RPC 2.0 session
    let mut child = Command::new(bin)
        .args(["mcp", "--db", db.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let stdout_pipe = child.stdout.take().unwrap();
    let saved_proj = root.join("saved_mix.djmix.json");
    let proj_obj: Value = serde_json::from_str(&std::fs::read_to_string(&proj_path).unwrap()).unwrap();
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_sonic_dna","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"search_tracks","arguments":{"limit":10}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"export_library","arguments":{"format":"csv","out_path":"file:///etc/passwd"}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"search_tracks","arguments":{"db_path":"\\\\attacker\\share\\x.db"}}}),
        json!(["bad-batch"]),
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"save_mix_project","arguments":{"project":proj_obj,"out_path":saved_proj.to_str().unwrap()}}}),
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"read_mix_project","arguments":{"project_path":saved_proj.to_str().unwrap()}}}),
    ];
    for req in &requests {
        writeln!(stdin, "{req}").unwrap();
    }
    stdin.flush().unwrap();
    drop(stdin);

    let reader = BufReader::new(stdout_pipe);
    let lines: Vec<Value> = reader
        .lines()
        .map(|l| serde_json::from_str(&l.unwrap()).expect("stdout must contain pure JSON-RPC only"))
        .collect();
    let status = child.wait().unwrap();
    assert!(status.success());
    assert_eq!(lines.len(), 10, "notification must produce no reply");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "dj-brain-studio");
    assert_eq!(lines[2]["result"]["tools"].as_array().unwrap().len(), 11);
    assert_eq!(lines[3]["result"]["isError"], false);
    let tracks_text = lines[4]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(tracks_text.contains("TRK-"));
    assert_eq!(lines[5]["result"]["isError"], true, "URI path must be rejected");
    assert_eq!(lines[6]["result"]["isError"], true, "UNC db_path must be rejected");
    assert_eq!(lines[7]["error"]["code"], -32600, "non-object JSON must return Invalid Request");
    assert_eq!(lines[8]["result"]["isError"], false, "save_mix_project must succeed");
    assert_eq!(lines[9]["result"]["isError"], false, "read_mix_project must succeed");
    assert!(lines[9]["result"]["content"][0]["text"].as_str().unwrap().contains("schema_version"));

    // Exercise edit_track_grid via second short MCP invocation using discovered track_id
    let tracks_val: Value = serde_json::from_str(tracks_text).unwrap();
    let first_tid = tracks_val[0]["track_id"].as_str().unwrap();
    let mut child2 = Command::new(bin)
        .args(["mcp", "--db", db.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin2 = child2.stdin.take().unwrap();
    writeln!(
        stdin2,
        "{}",
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"edit_track_grid","arguments":{"track_id":first_tid,"bpm":130.25,"first_beat_sec":0.25,"first_downbeat_sec":0.25}}})
    )
    .unwrap();
    stdin2.flush().unwrap();
    drop(stdin2);
    let resp2: Value = serde_json::from_str(&BufReader::new(child2.stdout.take().unwrap()).lines().next().unwrap().unwrap()).unwrap();
    assert!(child2.wait().unwrap().success());
    assert_eq!(resp2["result"]["isError"], false, "edit_track_grid must succeed");
    assert!(resp2["result"]["content"][0]["text"].as_str().unwrap().contains("130.25"));

    let _ = std::fs::remove_dir_all(&root);
}
