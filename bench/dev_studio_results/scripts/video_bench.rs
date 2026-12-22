// Reproducible offline video benchmark harness.
// Calls Quel's shipped helpers:
//   quel_core::render_svg_string_to_png
//   quel_core::build_ken_burns_ffmpeg_args
//   quel_core::compile_karaoke_ass
//   quel_core::build_final_assembly_ffmpeg_args
//   quel_core::detect_best_tts_engine
// It does NOT touch the TUI; /videocreator and /videogen are audited separately.
use quel_core::studio::storyboard::{
    build_final_assembly_ffmpeg_args, build_ken_burns_ffmpeg_args,
};
use quel_core::{
    compile_karaoke_ass, detect_best_tts_engine, render_svg_string_to_png, CaptionBeat, SafeZone,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(T[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(T[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn emblem_inner(svg: &str) -> String {
    let start = svg
        .find("<g>")
        .map(|i| i + 3)
        .unwrap_or(0);
    let end = svg.rfind("</g>").unwrap_or(svg.len());
    svg[start..end].to_string()
}

fn tech_scene_svg(
    eyebrow: &str,
    title: &str,
    metric: &str,
    metric_note: &str,
    bullets: &[&str],
    accent: &str,
    emblem: &str,
    show_emblem: bool,
) -> String {
    let bullets_svg: String = bullets
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let y = 700 + i as i32 * 68;
            format!(
                r##"<circle cx="138" cy="{cy}" r="7" fill="{accent}"/>
  <text x="166" y="{ty}" font-family="Inter, Liberation Sans, sans-serif" font-size="38" fill="#E6E8EC">{b}</text>"##,
                cy = y - 13,
                ty = y,
                b = xml(b)
            )
        })
        .collect::<Vec<_>>()
        .join("\n  ");
    let emblem_svg = if show_emblem {
        format!(
            r##"<g transform="translate(1650,300) scale(0.58)">{emblem}</g>"##,
            emblem = emblem
        )
    } else {
        String::new()
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 0 1920 1080">
  <defs>
    <radialGradient id="glow" cx="78%" cy="18%" r="60%">
      <stop offset="0%" stop-color="{accent}" stop-opacity="0.20"/>
      <stop offset="100%" stop-color="#0B0F17" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1920" height="1080" fill="#0B0F17"/>
  <rect width="1920" height="1080" fill="url(#glow)"/>
  <g stroke="#1E293B" stroke-width="1" opacity="0.55">
    <line x1="96" y1="116" x2="1824" y2="116"/>
    <line x1="96" y1="964" x2="1824" y2="964"/>
  </g>
  <rect x="96" y="150" width="14" height="54" fill="{accent}"/>
  <text x="130" y="192" font-family="JetBrains Mono, Liberation Mono, monospace" font-size="30" letter-spacing="3" fill="{accent}">{eyebrow}</text>
  <text x="96" y="334" font-family="Inter, Liberation Sans, sans-serif" font-size="88" font-weight="700" fill="#F8FAFC">{title}</text>
  <text x="96" y="548" font-family="Inter, Liberation Sans, sans-serif" font-size="156" font-weight="800" fill="{accent}">{metric}</text>
  <text x="96" y="606" font-family="JetBrains Mono, Liberation Mono, monospace" font-size="34" fill="#94A3B8">{metric_note}</text>
  {bullets_svg}
  <text x="1824" y="108" text-anchor="end" font-family="JetBrains Mono, Liberation Mono, monospace" font-size="22" fill="#64748B">QUEL + WARDEN · 8 GB LINUX LAPTOP</text>
  {emblem_svg}
</svg>"##
    )
}

fn tech_svg_1(emblem: &str) -> String {
    tech_scene_svg(
        "01 · PROBLEM",
        "Unpooled CLI memory bloat",
        "~3,300 MiB",
        "RAM used by 10 idle agents",
        &[
            "OpenCode 10 agents: 48 processes",
            "Baseline on the same 8 GB laptop",
            "Warden blocks 0/5 unsafe actions",
        ],
        "#F87171",
        emblem,
        false,
    )
}

fn tech_svg_2(emblem: &str) -> String {
    tech_scene_svg(
        "02 · SOLUTION",
        "Quel pooled mux",
        "~609 MiB",
        "RAM used by 10 pooled bots",
        &[
            "10 processes instead of 48",
            "Same 10 bots, multiplexed in one pool",
            "5.4x lower RAM footprint",
        ],
        "#4ADE80",
        emblem,
        false,
    )
}

fn tech_svg_3(emblem: &str) -> String {
    tech_scene_svg(
        "03 · PROOF",
        "Warden containment",
        "5 / 5",
        "unsafe actions blocked",
        &[
            "Base runtime: 0/5 blocked",
            "bwrap sandbox wall around every bot",
            "Blocked secrets and egress attempts",
        ],
        "#FBBF24",
        emblem,
        true,
    )
}

fn marketer_svg_1(emblem: &str) -> String {
    let _ = emblem;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1920" viewBox="0 0 1080 1920">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#191714"/>
      <stop offset="100%" stop-color="#2B2118"/>
    </linearGradient>
  </defs>
  <rect width="1080" height="1920" fill="url(#bg)"/>
  <rect x="110" y="190" width="224" height="18" rx="9" fill="#E8B04B"/>
  <text x="110" y="300" font-family="JetBrains Mono, Liberation Mono, monospace" font-size="34" letter-spacing="3" fill="#E8B04B">HUSH · A CALMER DAY</text>
  <text x="110" y="520" font-family="Inter, Liberation Sans, sans-serif" font-size="112" font-weight="800" fill="#FAF6F0">Scattered tools.</text>
  <text x="110" y="660" font-family="Inter, Liberation Sans, sans-serif" font-size="112" font-weight="800" fill="#FAF6F0">Privacy worries.</text>
  <text x="110" y="800" font-family="Inter, Liberation Sans, sans-serif" font-size="112" font-weight="800" fill="#E8B04B">A slow laptop.</text>
  <text x="110" y="980" font-family="Inter, Liberation Sans, sans-serif" font-size="56" fill="#D6C7B2">Sound familiar?</text>
  <g opacity="0.85">
    <rect x="110" y="1230" width="820" height="78" rx="22" fill="#3A2E22"/>
    <rect x="160" y="1350" width="690" height="78" rx="22" fill="#3A2E22"/>
    <rect x="110" y="1470" width="590" height="78" rx="22" fill="#3A2E22"/>
  </g>
</svg>"##
    )
}

fn marketer_svg_2(hero_uri: &str, _emblem: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1920" viewBox="0 0 1080 1920">
  <defs>
    <linearGradient id="shade" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#0B0F17" stop-opacity="0.72"/>
      <stop offset="36%" stop-color="#0B0F17" stop-opacity="0.05"/>
      <stop offset="62%" stop-color="#0B0F17" stop-opacity="0.08"/>
      <stop offset="100%" stop-color="#0B0F17" stop-opacity="0.92"/>
    </linearGradient>
  </defs>
  <rect width="1080" height="1920" fill="#0B0F17"/>
  <image x="0" y="0" width="1080" height="1920" preserveAspectRatio="xMidYMid slice" href="{hero_uri}"/>
  <rect width="1080" height="1920" fill="url(#shade)"/>
  <rect x="92" y="150" width="150" height="12" rx="6" fill="#E8B04B"/>
  <text x="92" y="286" font-family="JetBrains Mono, Liberation Mono, monospace" font-size="30" letter-spacing="3" fill="#E8B04B">ONE QUIET PLACE</text>
  <text x="84" y="430" font-family="Inter, Liberation Sans, sans-serif" font-size="142" font-weight="800" fill="#FAF6F0">One calm</text>
  <text x="84" y="574" font-family="Inter, Liberation Sans, sans-serif" font-size="142" font-weight="800" fill="#FAF6F0">place.</text>
  <text x="92" y="1280" font-family="Inter, Liberation Sans, sans-serif" font-size="62" font-weight="600" fill="#FAF6F0">Private notes.</text>
  <text x="92" y="1364" font-family="Inter, Liberation Sans, sans-serif" font-size="62" font-weight="600" fill="#E8B04B">Finish the day lighter.</text>
</svg>"##,
        hero_uri = hero_uri
    )
}

fn marketer_svg_3(emblem: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1920" viewBox="0 0 1080 1920">
  <rect width="1080" height="1920" fill="#FAF6F0"/>
  <circle cx="540" cy="500" r="320" fill="#F1E5D4"/>
  <g transform="translate(540,520) scale(0.78)">{emblem}</g>
  <text x="540" y="1040" text-anchor="middle" font-family="Inter, Liberation Sans, sans-serif" font-size="132" font-weight="800" fill="#1C1B1A">Hush</text>
  <text x="540" y="1148" text-anchor="middle" font-family="Inter, Liberation Sans, sans-serif" font-size="54" fill="#5B5147">Start calm today</text>
  <rect x="250" y="1216" width="580" height="104" rx="52" fill="#1F2937"/>
  <text x="540" y="1284" text-anchor="middle" font-family="Inter, Liberation Sans, sans-serif" font-size="46" font-weight="700" fill="#FAF6F0">hush.local</text>
</svg>"##
    )
}

fn run_ffmpeg(args: &[String]) -> Result<(), String> {
    let out = Command::new("ffmpeg")
        .args(args)
        .output()
        .map_err(|e| format!("spawn ffmpeg failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffmpeg exited {:?}\nargs: {:?}\nstderr:\n{}",
            out.status.code(),
            args,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

fn write_concat(path: &Path, clips: &[PathBuf]) {
    let body: String = clips
        .iter()
        .map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\'', "'\\''")))
        .collect();
    fs::write(path, body).expect("write concat list");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("usage: video_bench <tech|marketer> <out_root> <hero_jpg> <emblem_svg>");
        std::process::exit(2);
    }
    let mode = args[1].as_str();
    let out_root = PathBuf::from(&args[2]);
    let hero_jpg = PathBuf::from(&args[3]);
    let emblem_svg_path = PathBuf::from(&args[4]);
    let stills_dir = out_root.join("stills");
    let clips_dir = out_root.join("clips");
    fs::create_dir_all(&stills_dir).unwrap();
    fs::create_dir_all(&clips_dir).unwrap();

    let emblem_svg = fs::read_to_string(&emblem_svg_path).expect("read emblem svg");
    let emblem = emblem_inner(&emblem_svg);
    let hero_bytes = fs::read(&hero_jpg).expect("read hero jpg");
    let hero_uri = format!("data:image/jpeg;base64,{}", b64(&hero_bytes));

    let (is_portrait, width, height, target_dur, safe, beats, scenes): (
        bool,
        u32,
        u32,
        f32,
        SafeZone,
        Vec<CaptionBeat>,
        Vec<(&str, f32, &str)>,
    ) = if mode == "tech" {
        (
            false,
            1920,
            1080,
            20.0,
            SafeZone::landscape_16x9(),
            vec![
                CaptionBeat { start_secs: 0.0, end_secs: 3.5, text: "Unpooled CLI bloat: 3,300 MiB RAM and 48 processes.".into() },
                CaptionBeat { start_secs: 3.5, end_secs: 6.0, text: "That is 10 OpenCode agents just sitting idle.".into() },
                CaptionBeat { start_secs: 6.0, end_secs: 10.0, text: "Quel pools them into one mux: 609 MiB RAM, 10 processes.".into() },
                CaptionBeat { start_secs: 10.0, end_secs: 14.0, text: "Same 8 GB laptop. 5.4 times less memory.".into() },
                CaptionBeat { start_secs: 14.0, end_secs: 17.0, text: "Warden containment blocks 5 of 5 unsafe actions.".into() },
                CaptionBeat { start_secs: 17.0, end_secs: 20.0, text: "Base runtime blocks 0 of 5. Proof, not promises.".into() },
            ],
            vec![
                ("tech-scene1-problem", 6.0, "zoom in"),
                ("tech-scene2-solution", 8.0, "pan right"),
                ("tech-scene3-proof", 6.0, "zoom out"),
            ],
        )
    } else if mode == "marketer" {
        (
            true,
            1080,
            1920,
            15.0,
            SafeZone::portrait_9x16(),
            vec![
                CaptionBeat { start_secs: 0.0, end_secs: 2.0, text: "Tools feel like a second job.".into() },
                CaptionBeat { start_secs: 2.0, end_secs: 4.0, text: "Messy. Private. Slow.".into() },
                CaptionBeat { start_secs: 4.0, end_secs: 7.5, text: "One calm place for your notes.".into() },
                CaptionBeat { start_secs: 7.5, end_secs: 11.0, text: "Finish the day lighter.".into() },
                CaptionBeat { start_secs: 11.0, end_secs: 13.0, text: "Calm starts here.".into() },
                CaptionBeat { start_secs: 13.0, end_secs: 15.0, text: "hush dot local".into() },
            ],
            vec![
                ("marketer-scene1-hook", 4.0, "zoom in"),
                ("marketer-scene2-benefit", 7.0, "pan right"),
                ("marketer-scene3-cta", 4.0, "zoom out"),
            ],
        )
    } else {
        eprintln!("unknown mode: {mode}");
        std::process::exit(2);
    };

    let svgs: Vec<String> = match mode {
        "tech" => vec![
            tech_svg_1(&emblem),
            tech_svg_2(&emblem),
            tech_svg_3(&emblem),
        ],
        _ => vec![
            marketer_svg_1(&emblem),
            marketer_svg_2(&hero_uri, &emblem),
            marketer_svg_3(&emblem),
        ],
    };

    let still_t0 = Instant::now();
    let mut still_paths: Vec<PathBuf> = Vec::new();
    for (i, svg) in svgs.iter().enumerate() {
        let slug = format!("{}-scene{}", mode, i + 1);
        let res = render_svg_string_to_png(svg, &stills_dir, &slug).expect("render still via resvg");
        println!("STILL_{}={}", i + 1, res.path.display());
        still_paths.push(res.path);
    }
    println!("STILL_RENDER_MS={}", still_t0.elapsed().as_millis());

    let ass = compile_karaoke_ass(&beats, is_portrait, &safe, "Inter");
    let ass_path = out_root.join("captions.ass");
    fs::write(&ass_path, &ass).expect("write ass");

    let clips_t0 = Instant::now();
    let mut clips: Vec<PathBuf> = Vec::new();
    for (i, (slug, dur, camera)) in scenes.iter().enumerate() {
        let clip = clips_dir.join(format!("{slug}.mp4"));
        let args = build_ken_burns_ffmpeg_args(
            &still_paths[i],
            &clip,
            *dur,
            30,
            width,
            height,
            camera,
        );
        let t = Instant::now();
        run_ffmpeg(&args).expect("ken burns ffmpeg failed");
        println!("CLIP_{}_MS={}", i + 1, t.elapsed().as_millis());
        clips.push(clip);
    }
    println!("CLIPS_TOTAL_MS={}", clips_t0.elapsed().as_millis());

    let concat_path = out_root.join("concat.txt");
    write_concat(&concat_path, &clips);
    let final_mp4 = out_root.join(format!("{mode}-launch.mp4"));
    let final_args = build_final_assembly_ffmpeg_args(
        &concat_path,
        None,
        Some(&ass_path),
        &final_mp4,
    );
    let final_t0 = Instant::now();
    run_ffmpeg(&final_args).expect("final assembly ffmpeg failed");
    println!("FINAL_ASSEMBLY_MS={}", final_t0.elapsed().as_millis());
    println!("TTS_ENGINE={}", detect_best_tts_engine().label());
    println!("ASS_PATH={}", ass_path.display());
    println!("FINAL_MP4={}", final_mp4.display());
    println!("WIDTH={width}");
    println!("HEIGHT={height}");
    println!("TARGET_DURATION_S={target_dur}");
    println!("AUDIO_TRACK=none");
    println!("STILL_COUNT={}", still_paths.len());
    println!("CLIP_COUNT={}", clips.len());
}
