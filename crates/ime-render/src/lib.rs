//! 候选窗渲染：输入 [`CandidateView`]，输出预乘 alpha 的 RGBA 位图（[`tiny_skia::Pixmap`]）。
//! 各平台壳只需要把位图贴到自己的窗口/surface 上；外观逻辑只在这里写一次。

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};
use ime_core::{Menu, Rgba, Snapshot, Theme};
pub use tiny_skia::Pixmap;
use tiny_skia::{FillRule, Paint, PathBuilder, Rect, Stroke, Transform};

/// 渲染所需的最小视图。
#[derive(Clone, Debug, Default)]
pub struct CandidateView<'a> {
    pub preedit: Option<&'a str>,
    pub items: Vec<Item<'a>>,
    pub highlighted: usize,
    /// 底部翻页提示，例如 `-/=翻页  2…`
    pub footer: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Item<'a> {
    pub label: String,
    pub text: &'a str,
    pub comment: Option<&'a str>,
}

impl<'a> CandidateView<'a> {
    pub fn from_menu(preedit: Option<&'a str>, menu: &'a Menu) -> Self {
        Self {
            preedit,
            items: menu
                .candidates
                .iter()
                .enumerate()
                .map(|(i, c)| Item {
                    label: menu.label(i),
                    text: &c.text,
                    comment: c.comment.as_deref(),
                })
                .collect(),
            highlighted: menu.highlighted,
            footer: page_hint_string(menu, "-/="),
        }
    }

    pub fn from_snapshot(s: &'a Snapshot) -> Self {
        Self::from_menu(s.preedit.as_ref().map(|p| p.text.as_str()), &s.menu)
    }

    pub fn from_snapshot_with_keys(s: &'a Snapshot, keys: &str) -> Self {
        let mut v = Self::from_menu(s.preedit.as_ref().map(|p| p.text.as_str()), &s.menu);
        v.footer = page_hint_string(&s.menu, keys);
        v
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.preedit.is_none()
    }
}

/// 有候选时提示翻页键。第 1 页且还有下页时写 `1…`，已经翻过或到末页时写页码。
pub fn page_hint_string(menu: &Menu, keys: &str) -> Option<String> {
    if menu.candidates.is_empty() {
        return None;
    }
    let n = menu.page_no + 1;
    let rest = if menu.is_last_page {
        String::new()
    } else {
        "…".into()
    };
    Some(format!("{keys}翻页  {n}{rest}"))
}

/// 日文方案 '-' 是长音，提示用 =/+；中文（按 US 布局解释）用 -/=。
pub fn page_keys_for_schema(schema_id: &str) -> &'static str {
    if schema_id == "soup_japanese" {
        "=/+"
    } else {
        "-/="
    }
}

/// 布局结果（逻辑像素，乘以 scale 前）。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// 每个候选项的外框 (x, y, w, h)，可用于鼠标点选。
    pub item_rects: Vec<(f32, f32, f32, f32)>,
}

pub struct Renderer {
    fonts: FontSystem,
    cache: SwashCache,
    pub theme: Theme,
}

fn color(c: Rgba) -> Color {
    Color::rgba(c.0, c.1, c.2, c.3)
}

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, c.3);
    p.anti_alias = true;
    p
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r == 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    // 用三次贝塞尔近似圆角（k = 0.5523）
    let k = 0.5523 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

struct Segment<'a> {
    text: &'a str,
    color: Rgba,
}

impl Renderer {
    /// 加载系统字体。常驻进程只做一次；之后的渲染都复用字形缓存。
    pub fn new(theme: Theme) -> Self {
        Self::with_font_system(FontSystem::new(), theme)
    }

    pub fn with_font_system(fonts: FontSystem, theme: Theme) -> Self {
        Self {
            fonts,
            cache: SwashCache::new(),
            theme,
        }
    }

    fn shape(&mut self, text: &str, scale: f32) -> (Buffer, f32) {
        let metrics = Metrics::new(self.theme.font_size * scale, self.theme.line_height * scale);
        let mut buf = Buffer::new(&mut self.fonts, metrics);
        let attrs = match &self.theme.font_family {
            Some(f) => Attrs::new().family(Family::Name(f.as_str())),
            None => Attrs::new().family(Family::SansSerif),
        };
        buf.set_size(&mut self.fonts, None, None);
        buf.set_text(&mut self.fonts, text, &attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.fonts, false);
        let w = buf.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
        (buf, w)
    }

    fn measure(&mut self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        self.shape(text, 1.0).1
    }

    /// 只做布局，不画。
    pub fn layout(&mut self, view: &CandidateView) -> Layout {
        let t = self.theme.clone();
        let mut y = t.padding;
        let mut width: f32 = 0.0;
        if t.show_preedit {
            if let Some(p) = view.preedit {
                width = width.max(self.measure(p));
                y += t.line_height;
            }
        }
        let mut rects = Vec::new();
        let gap = 4.0;
        let mut x = t.padding;
        for (i, item) in view.items.iter().enumerate() {
            let w = self.item_width(item, gap);
            if t.horizontal {
                if i > 0 {
                    x += t.item_spacing;
                }
                rects.push((x - gap, y, w + 2.0 * gap, t.line_height));
                x += w;
                width = width.max(x - t.padding);
            } else {
                rects.push((t.padding - gap, y, w + 2.0 * gap, t.line_height));
                width = width.max(w);
                y += t.line_height;
            }
        }
        if t.horizontal && !view.items.is_empty() {
            y += t.line_height;
        }
        if let Some(f) = &view.footer {
            width = width.max(self.measure(f));
            y += t.line_height;
        }
        Layout {
            width: (width + 2.0 * t.padding).ceil(),
            height: (y + t.padding).ceil(),
            item_rects: rects,
        }
    }

    fn segments<'a>(&self, item: &'a Item<'a>) -> Vec<Segment<'a>> {
        let mut v = vec![
            Segment {
                text: &item.label,
                color: self.theme.label,
            },
            Segment {
                text: item.text,
                color: self.theme.text,
            },
        ];
        if let Some(c) = item.comment {
            v.push(Segment {
                text: c,
                color: self.theme.comment,
            });
        }
        v
    }

    fn item_width(&mut self, item: &Item, gap: f32) -> f32 {
        let mut w = self.measure(&item.label) + gap + self.measure(item.text);
        if let Some(c) = item.comment {
            w += gap + self.measure(c);
        }
        w
    }

    /// 渲染为位图。`scale` 是设备像素比（Retina = 2.0）。视图为空时返回 None（平台壳应隐藏窗口）。
    pub fn render(&mut self, view: &CandidateView, scale: f32) -> Option<Pixmap> {
        if view.is_empty() {
            return None;
        }
        let layout = self.layout(view);
        let t = self.theme.clone();
        let (pw, ph) = (
            (layout.width * scale).ceil() as u32,
            (layout.height * scale).ceil() as u32,
        );
        let mut pm = Pixmap::new(pw.max(1), ph.max(1))?;
        let ts = Transform::from_scale(scale, scale);

        if let Some(bg) = rounded_rect(
            0.5,
            0.5,
            layout.width - 1.0,
            layout.height - 1.0,
            t.corner_radius,
        ) {
            pm.fill_path(&bg, &paint(t.background), FillRule::Winding, ts, None);
            pm.stroke_path(
                &bg,
                &paint(t.border),
                &Stroke {
                    width: 1.0,
                    ..Default::default()
                },
                ts,
                None,
            );
        }

        let mut y = t.padding;
        if t.show_preedit {
            if let Some(p) = view.preedit {
                self.draw_text(&mut pm, p, t.padding, y, t.text, scale);
                y += t.line_height;
            }
        }
        let _ = y;
        let gap = 4.0;
        for (i, item) in view.items.iter().enumerate() {
            let (rx, ry, rw, rh) = layout.item_rects[i];
            let selected = i == view.highlighted;
            if selected {
                if let Some(hl) = rounded_rect(rx, ry, rw, rh, t.corner_radius / 2.0) {
                    pm.fill_path(
                        &hl,
                        &paint(t.highlight_background),
                        FillRule::Winding,
                        ts,
                        None,
                    );
                }
            }
            let mut x = rx + gap;
            for seg in self.segments(item) {
                let c = if selected {
                    t.highlight_text
                } else {
                    seg.color
                };
                let text = seg.text.to_string();
                self.draw_text(&mut pm, &text, x, ry, c, scale);
                x += self.measure(&text) + gap;
            }
        }
        if let Some(f) = &view.footer {
            let fy = if let Some((_, ry, _, rh)) = layout.item_rects.last() {
                ry + rh
            } else {
                t.padding
            };
            self.draw_text(&mut pm, f, t.padding, fy, t.comment, scale);
        }
        Some(pm)
    }

    fn draw_text(&mut self, pm: &mut Pixmap, text: &str, x: f32, y: f32, c: Rgba, scale: f32) {
        if text.is_empty() {
            return;
        }
        let (buf, _) = self.shape(text, scale);
        let (ox, oy) = ((x * scale).round() as i32, (y * scale).round() as i32);
        let (w, h) = (pm.width() as i32, pm.height() as i32);
        let pixels = pm.pixels_mut();
        buf.draw(
            &mut self.fonts,
            &mut self.cache,
            color(c),
            |gx, gy, gw, gh, col| {
                let a = col.a() as u32;
                if a == 0 {
                    return;
                }
                for yy in gy..gy + gh as i32 {
                    for xx in gx..gx + gw as i32 {
                        let (px, py) = (ox + xx, oy + yy);
                        if px < 0 || py < 0 || px >= w || py >= h {
                            continue;
                        }
                        let d = &mut pixels[(py * w + px) as usize];
                        // src-over，目标为预乘 alpha
                        let inv = 255 - a;
                        let blend =
                            |s: u8, dch: u8| ((s as u32 * a + dch as u32 * inv + 127) / 255) as u8;
                        let r = blend(col.r(), d.red());
                        let g = blend(col.g(), d.green());
                        let b = blend(col.b(), d.blue());
                        let na = (a + (d.alpha() as u32 * inv + 127) / 255).min(255) as u8;
                        if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(
                            r.min(na),
                            g.min(na),
                            b.min(na),
                            na,
                        ) {
                            *d = p;
                        }
                    }
                }
            },
        );
    }
}

/// 预乘 RGBA → 预乘 BGRA（= 小端下的 wl_shm ARGB8888 / CoreGraphics premultipliedFirst+byteOrder32Little）。
pub fn to_bgra(pm: &Pixmap) -> Vec<u8> {
    let mut out = pm.data().to_vec();
    for px in out.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ime_core::Candidate;

    fn menu() -> Menu {
        Menu {
            candidates: vec![
                Candidate::new("你好"),
                Candidate {
                    text: "日本語".into(),
                    comment: Some("にほんご".into()),
                },
            ],
            labels: vec!["1".into(), "2".into()],
            ..Default::default()
        }
    }

    #[test]
    fn renders_nonempty_bitmap() {
        let m = menu();
        let view = CandidateView::from_menu(Some("ni hao"), &m);
        let mut r = Renderer::new(Theme::default());
        let l = r.layout(&view);
        assert_eq!(l.item_rects.len(), 2);
        assert!(l.width > 50.0 && l.height > 20.0);
        let pm = r.render(&view, 2.0).unwrap();
        assert_eq!(pm.width(), (l.width * 2.0).ceil() as u32);
        // 高亮色应该出现在位图里
        let hl = Theme::default().highlight_background;
        assert!(pm
            .pixels()
            .iter()
            .any(|p| p.red() == hl.0 && p.green() == hl.1 && p.blue() == hl.2));
        assert_eq!(to_bgra(&pm).len(), (pm.width() * pm.height() * 4) as usize);
    }

    #[test]
    fn empty_view_renders_nothing() {
        let m = Menu::default();
        let mut r = Renderer::new(Theme::default());
        assert!(r.render(&CandidateView::from_menu(None, &m), 1.0).is_none());
    }
}
