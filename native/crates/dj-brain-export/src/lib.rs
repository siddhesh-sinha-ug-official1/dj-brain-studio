//! Exporters: Rekordbox/djay XML, M3U8, HiBy DAP M3U (+ verifier), and Excel Synergy Matrix (.xlsx).

use dj_brain_core::{TrackSummary, atomic_write_bytes, score_transition, strip_win_verbatim_str};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

const URI_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}')
    .add(b'&')
    .add(b'+')
    .add(b'=');

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Excel writer error: {0}")]
    Xlsx(#[from] rust_xlsxwriter::XlsxError),
}

fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// Neutralize spreadsheet formula injection (`=`, `+`, `-`, `@`, `\t`, `\r`, `\n`).
pub fn neutralize_excel_formula(val: &str) -> String {
    if let Some(first) = val.chars().next()
        && matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r' | '\n')
    {
        format!("'{val}")
    } else {
        val.to_string()
    }
}

fn path_to_rekordbox_uri(abs_path: &str) -> String {
    let norm = strip_win_verbatim_str(abs_path).replace('\\', "/");
    let parts: Vec<String> = norm
        .split('/')
        .map(|seg| {
            if seg.len() == 2 && seg.ends_with(':') && seg.as_bytes()[0].is_ascii_alphabetic() {
                seg.to_string()
            } else {
                utf8_percent_encode(seg, URI_ENCODE_SET).to_string()
            }
        })
        .collect();
    let joined = parts.join("/");
    if joined.starts_with('/') {
        format!("file://localhost{joined}")
    } else {
        format!("file://localhost/{joined}")
    }
}

/// Export a Rekordbox/djay-compatible `DJ_PLAYLISTS` XML with DJ Bins and hot cues.
pub fn export_rekordbox_xml(
    tracks: &[TrackSummary],
    out_path: &Path,
    performance_16cue: bool,
) -> Result<ExportStats, ExportError> {
    let mut xml = String::with_capacity(tracks.len() * 512 + 1024);
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<DJ_PLAYLISTS Version=\"1.0.0\">\n");
    xml.push_str("  <PRODUCT Name=\"DJ Brain Studio\" Version=\"1.0.0\" Company=\"DJ Brain Studio\"/>\n");
    xml.push_str(&format!("  <COLLECTION Entries=\"{}\">\n", tracks.len()));

    let mut id_map: BTreeMap<&str, usize> = BTreeMap::new();
    let mut bins: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let max_cues = if performance_16cue { 16 } else { 8 };

    for (idx, t) in tracks.iter().enumerate() {
        let num_id = idx + 1;
        id_map.insert(t.track_id.as_str(), num_id);
        bins.entry(t.dj_bin.clone()).or_default().push(num_id);
        let loc = path_to_rekordbox_uri(&t.abs_path);
        xml.push_str(&format!(
            "    <TRACK TrackID=\"{num_id}\" Name=\"{}\" Artist=\"{}\" Album=\"{}\" Genre=\"{}\" TotalTime=\"{:.0}\" AverageBpm=\"{:.2}\" Tonality=\"{}\" Location=\"{}\">\n",
            xml_escape(&t.title),
            xml_escape(&t.artist),
            xml_escape(&t.album),
            xml_escape(&t.genre),
            t.duration_sec.max(0.0),
            t.bpm.max(0.0),
            xml_escape(&t.camelot_key),
            xml_escape(&loc),
        ));
        xml.push_str(&format!(
            "      <TEMPO Inizio=\"{:.3}\" Bpm=\"{:.2}\" Metro=\"4/4\" Battito=\"1\"/>\n",
            t.first_downbeat_sec.max(0.0),
            t.bpm.max(40.0)
        ));
        for (c_idx, (slot, &sec)) in t.hot_cues.iter().take(max_cues).enumerate() {
            xml.push_str(&format!(
                "      <POSITION_MARK Name=\"Cue {}\" Type=\"0\" Start=\"{:.3}\" Num=\"{c_idx}\"/>\n",
                xml_escape(slot),
                sec.max(0.0),
            ));
        }
        xml.push_str("    </TRACK>\n");
    }
    xml.push_str("  </COLLECTION>\n");
    xml.push_str("  <PLAYLISTS>\n");
    xml.push_str(&format!(
        "    <NODE Type=\"0\" Name=\"ROOT\" Count=\"{}\">\n",
        bins.len() + 1
    ));
    xml.push_str(&format!(
        "      <NODE Name=\"All Tracks\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n",
        tracks.len()
    ));
    for id in id_map.values() {
        xml.push_str(&format!("        <TRACK Key=\"{id}\"/>\n"));
    }
    xml.push_str("      </NODE>\n");
    for (bin_name, ids) in &bins {
        xml.push_str(&format!(
            "      <NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n",
            xml_escape(bin_name),
            ids.len()
        ));
        for id in ids {
            xml.push_str(&format!("        <TRACK Key=\"{id}\"/>\n"));
        }
        xml.push_str("      </NODE>\n");
    }
    xml.push_str("    </NODE>\n  </PLAYLISTS>\n</DJ_PLAYLISTS>\n");
    atomic_write_bytes(out_path, xml.as_bytes())?;
    Ok(ExportStats {
        out_path: out_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        format: "rekordbox-xml".to_string(),
    })
}

pub fn export_m3u8(tracks: &[TrackSummary], out_path: &Path) -> Result<ExportStats, ExportError> {
    let mut out = String::from("#EXTM3U\n");
    let clean_meta = |s: &str| s.replace(['\r', '\n'], " ");
    for t in tracks {
        out.push_str(&format!(
            "#EXTINF:{:.0},{} - {}\n{}\n",
            t.duration_sec.max(0.0),
            clean_meta(&t.artist),
            clean_meta(&t.title),
            clean_meta(strip_win_verbatim_str(&t.abs_path))
        ));
    }
    atomic_write_bytes(out_path, out.as_bytes())?;
    Ok(ExportStats {
        out_path: out_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        format: "m3u8".to_string(),
    })
}

pub fn export_hiby_m3u(
    tracks: &[TrackSummary],
    out_path: &Path,
    hiby_prefix: &str,
) -> Result<ExportStats, ExportError> {
    let pref = if hiby_prefix.ends_with('\\') || hiby_prefix.ends_with('/') {
        hiby_prefix.to_string()
    } else {
        format!("{hiby_prefix}\\")
    };
    let mut out = String::new();
    for t in tracks {
        let rel_win = t.rel_path.replace('/', "\\");
        out.push_str(&format!("{pref}{rel_win}\r\n"));
    }
    atomic_write_bytes(out_path, out.as_bytes())?;
    Ok(ExportStats {
        out_path: out_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        format: "hiby-m3u".to_string(),
    })
}

pub fn verify_hiby_m3u(path: &Path, expected_prefix: &str) -> Result<VerifyReport, ExportError> {
    let text = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut bad = 0usize;
    for l in &lines {
        if !l.starts_with(expected_prefix) {
            bad += 1;
        }
    }
    Ok(VerifyReport {
        ok: bad == 0 && !lines.is_empty(),
        total_entries: lines.len(),
        invalid_entries: bad,
    })
}

pub fn export_csv(tracks: &[TrackSummary], out_path: &Path) -> Result<ExportStats, ExportError> {
    let mut out = String::from(
        "track_id,title,artist,bpm,camelot_key,sub_root_note,energy,lufs,vocal,dj_bin,quality_tier,dup_group,rel_path\n",
    );
    let csv_esc = |s: &str| {
        let single = s.replace(['\r', '\n'], " ");
        let safe = neutralize_excel_formula(&single);
        if safe.contains(',') || safe.contains('"') || safe.contains('\n') || safe.contains('\r') {
            format!("\"{}\"", safe.replace('"', "\"\""))
        } else {
            safe
        }
    };
    for t in tracks {
        out.push_str(&format!(
            "{},{},{},{:.2},{},{},{:.2},{:.2},{:.2},{},{},{},{}\n",
            csv_esc(&t.track_id),
            csv_esc(&t.title),
            csv_esc(&t.artist),
            t.bpm,
            csv_esc(&t.camelot_key),
            csv_esc(&t.sub_root_note),
            t.energy_score,
            t.lufs_integrated,
            t.vocal_overall,
            csv_esc(&t.dj_bin),
            csv_esc(&t.quality_tier),
            csv_esc(&t.dup_group),
            csv_esc(&t.rel_path),
        ));
    }
    atomic_write_bytes(out_path, out.as_bytes())?;
    Ok(ExportStats {
        out_path: out_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        format: "csv".to_string(),
    })
}

/// Export multi-sheet Excel Synergy Matrix & Catalog (`rust_xlsxwriter`, formula-injection safe).
pub fn export_synergy_xlsx(tracks: &[TrackSummary], out_path: &Path) -> Result<ExportStats, ExportError> {
    let mut wb = Workbook::new();
    let hdr_fmt = Format::new().set_bold();

    let ws_cat = wb.add_worksheet();
    ws_cat.set_name("Library Catalog")?;
    let headers = [
        "Track ID", "Title", "Artist", "BPM", "Camelot", "Sub Root", "Energy",
        "LUFS", "Vocal", "DJ Bin", "Quality Tier", "Dup Group", "Relative Path",
    ];
    for (c, h) in headers.iter().enumerate() {
        ws_cat.write_string_with_format(0, c as u16, *h, &hdr_fmt)?;
    }
    for (r_idx, t) in tracks.iter().enumerate() {
        let r = (r_idx + 1) as u32;
        ws_cat.write_string(r, 0, neutralize_excel_formula(&t.track_id))?;
        ws_cat.write_string(r, 1, neutralize_excel_formula(&t.title))?;
        ws_cat.write_string(r, 2, neutralize_excel_formula(&t.artist))?;
        ws_cat.write_number(r, 3, t.bpm)?;
        ws_cat.write_string(r, 4, neutralize_excel_formula(&t.camelot_key))?;
        ws_cat.write_string(r, 5, neutralize_excel_formula(&t.sub_root_note))?;
        ws_cat.write_number(r, 6, t.energy_score)?;
        ws_cat.write_number(r, 7, t.lufs_integrated)?;
        ws_cat.write_number(r, 8, t.vocal_overall)?;
        ws_cat.write_string(r, 9, neutralize_excel_formula(&t.dj_bin))?;
        ws_cat.write_string(r, 10, neutralize_excel_formula(&t.quality_tier))?;
        ws_cat.write_string(r, 11, neutralize_excel_formula(&t.dup_group))?;
        ws_cat.write_string(r, 12, neutralize_excel_formula(&t.rel_path))?;
    }

    let ws_syn = wb.add_worksheet();
    ws_syn.set_name("Top Synergy Matches")?;
    let syn_hdr = [
        "Source Track", "Candidate Track", "Score", "Harmonic", "BPM Ratio", "Sub-Bass", "Vocal Clear",
    ];
    for (c, h) in syn_hdr.iter().enumerate() {
        ws_syn.write_string_with_format(0, c as u16, *h, &hdr_fmt)?;
    }
    let mut row = 1u32;
    let cap = tracks.len().min(60);
    for (i, src) in tracks.iter().take(cap).enumerate() {
        let mut cands: Vec<_> = tracks
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, d)| (d, score_transition(src, d)))
            .collect();
        cands.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
        for (dst, sc) in cands.into_iter().take(5) {
            ws_syn.write_string(row, 0, neutralize_excel_formula(&format!("{} - {}", src.artist, src.title)))?;
            ws_syn.write_string(row, 1, neutralize_excel_formula(&format!("{} - {}", dst.artist, dst.title)))?;
            ws_syn.write_number(row, 2, sc.total)?;
            ws_syn.write_string(row, 3, &sc.harmonic_label)?;
            ws_syn.write_number(row, 4, sc.bpm_ratio)?;
            ws_syn.write_string(row, 5, &sc.sub_label)?;
            ws_syn.write_number(row, 6, sc.vocal_clearance)?;
            row += 1;
        }
    }

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    wb.save(out_path)?;
    Ok(ExportStats {
        out_path: out_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        format: "xlsx".to_string(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportStats {
    pub out_path: String,
    pub track_count: usize,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub ok: bool,
    pub total_entries: usize,
    pub invalid_entries: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutralizes_excel_formulas_and_escapes_xml() {
        assert_eq!(neutralize_excel_formula("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");
        assert_eq!(neutralize_excel_formula("+1+1"), "'+1+1");
        assert_eq!(neutralize_excel_formula("\n=1+1"), "'\n=1+1");
        assert_eq!(neutralize_excel_formula("Safe Title"), "Safe Title");
        assert_eq!(xml_escape("A & <B>"), "A &amp; &lt;B&gt;");
    }
}
