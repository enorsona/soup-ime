//! 渲染一个示例候选列表到 PNG：
//!   cargo run -p ime-render --example render_sample -- target/candidates.png [--vertical] [--scale 2]

use ime_core::{Candidate, Menu, Theme};
use ime_render::{CandidateView, Renderer};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .iter()
        .find(|a| a.ends_with(".png"))
        .cloned()
        .unwrap_or_else(|| "target/candidates.png".into());
    let scale: f32 = args
        .iter()
        .position(|a| a == "--scale")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.0);
    let theme = Theme {
        horizontal: !args.iter().any(|a| a == "--vertical"),
        ..Theme::default()
    };

    let menu = Menu {
        candidates: vec![
            Candidate::new("你好"),
            Candidate::new("拟好"),
            Candidate {
                text: "日本語".into(),
                comment: Some("にほんご".into()),
            },
            Candidate {
                text: "hello".into(),
                comment: Some("en".into()),
            },
            Candidate::new("尼"),
        ],
        highlighted: 0,
        labels: (1..=5).map(|i| i.to_string()).collect(),
        ..Default::default()
    };

    let t0 = Instant::now();
    let mut r = Renderer::new(theme);
    let t_fonts = t0.elapsed();
    let view = CandidateView::from_menu(Some("ni hao"), &menu);
    let t1 = Instant::now();
    let pm = r.render(&view, scale).expect("render");
    let t_first = t1.elapsed();
    let t2 = Instant::now();
    let _ = r.render(&view, scale).expect("render");
    let t_warm = t2.elapsed();

    pm.save_png(&out).expect("save png");
    println!(
        "wrote {out} ({}x{}) font load {:.1}ms, first frame {:.2}ms, warm frame {:.2}ms",
        pm.width(),
        pm.height(),
        t_fonts.as_secs_f64() * 1e3,
        t_first.as_secs_f64() * 1e3,
        t_warm.as_secs_f64() * 1e3
    );
}
