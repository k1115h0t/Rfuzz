//! A compact reading order for a report: identify the files, explain the
//! selected count, then show a few comparable figures.
use super::*;

pub(super) fn relative(now: u64, baseline: u64) -> String {
    if baseline == 0 {
        return "—".into();
    }
    let diff = i128::from(now) - i128::from(baseline);
    let percent = 100.0 * diff as f64 / baseline as f64;
    if diff == 0 {
        "0.0%".into()
    } else if percent.abs() < 0.05 {
        if diff > 0 {
            "↑ <0.1%".into()
        } else {
            "↓ <0.1%".into()
        }
    } else if percent.abs() > 99999.0 {
        format!("{percent:+.2e}%")
    } else {
        format!("{percent:+.1}%")
    }
}

fn sentence(lang: Lang, label: &str, now: u64, base: u64, width: u16) -> String {
    let a = number(now.into(), 16, false);
    let b = number(base.into(), 16, false);
    let delta = i128::from(now) - i128::from(base);
    let change = relative(now, base);
    // Rounded scientific notation can hide a small, real difference.
    let short = |n: u64| number(n.into(), 9, false);
    if delta != 0 && (a == b || short(now) == short(base)) {
        let diff = number(delta, 13, true);
        return format!("{label}   {} {diff}   {change}", lang.t("变化", "Change"));
    }
    let msg = match (lang, now.cmp(&base)) {
        (Lang::Zh, std::cmp::Ordering::Equal) => format!("{label}与基准相同，均为 {a}。"),
        (Lang::En, std::cmp::Ordering::Equal) => format!("{label} stayed at {a}."),
        (Lang::Zh, _) if base == 0 => format!("{label}从 0 增至 {a}。基准为零，无法计算相对变化。"),
        (Lang::En, _) if base == 0 => {
            format!("{label} rose from 0 to {a}. No percentage for a zero baseline.")
        }
        (Lang::Zh, _) => {
            let verb = if delta < 0 { "降至" } else { "增至" };
            let amount = if label == "错误" || label == "超时" {
                " 次"
            } else {
                ""
            };
            format!("{label}从 {b}{amount}{verb} {a}{amount}（{change}）")
        }
        (Lang::En, _) => {
            let verb = if delta < 0 { "fell" } else { "rose" };
            format!("{label} {verb} from {b} to {a} ({change}).")
        }
    };
    if msg.width() <= width as usize {
        return msg;
    }
    let reason = if base == 0 {
        lang.t("基准为零", "zero baseline")
    } else {
        &change
    };
    let text = format!("{label}   {} → {}   {reason}", short(base), short(now));
    if text.width() <= width as usize {
        text
    } else {
        format!("{label}   {} → {}", short(base), short(now))
    }
}

pub(super) fn draw(
    ui: &mut Ui,
    area: Rect,
    app: &App,
    current: &Report,
    (label, value): (&str, Option<u64>),
    previous: Option<u64>,
) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let old = app.baseline.as_ref();
    let top = row(area, 0);
    let split = top.width / 2;
    let source = |ui: &mut Ui, rect: Rect, report: &Report, is_base: bool| {
        let (id, role, color) = if is_base {
            ("B", t("基准", "Baseline"), VIOLET)
        } else {
            ("A", t("当前", "Current"), CYAN)
        };
        let w = rect.width - role.width() as u16 - 8;
        let title = match (current.path(), old.and_then(Report::path), report.path()) {
            (Some(a), Some(b), Some(p)) if a.file_name() == b.file_name() => path_label(p, w),
            _ => report_name(report, lang, w),
        };
        ui.line(
            rect,
            Line::from(vec![
                format!(" {id} ").bg(color).fg(BG).bold(),
                format!(" {role}  ").fg(color),
                title.fg(TEXT).bold(),
            ]),
        );
    };
    if let Some(b) = old {
        source(ui, slice(top, 0, split - 1), current, false);
        source(ui, tail(top, split), b, true);
    } else {
        let add = t(" C  添加基准 ", " C  Add a baseline ");
        source(
            ui,
            slice(top, 0, top.width - add.width() as u16 - 1),
            current,
            false,
        );
        ui.right(top, add.fg(VIOLET).bg(LIFT).bold());
        ui.bind(tail(top, add.width() as u16), KeyCode::Char('c'));
    }
    let s = &current.summary;
    let headline = row(area, if area.height >= 6 { 2 } else { 1 });
    let text = match (old, value, previous) {
        (Some(_), Some(now), Some(before)) => {
            sentence(lang, label, now, before, headline.width - 4)
        }
        (Some(_), _, _) | (_, None, _) => t(
            "摘要未记录这个分类，无法显示该项数据。",
            "No breakdown was recorded for this category.",
        )
        .to_owned(),
        (None, Some(_), _) => {
            let done = number(s.completed.into(), 10, false);
            let total = number(s.total.into(), 10, false);
            let count = number(s.errors.into(), 10, false);
            let requests = number(s.requests.into(), 10, false);
            match (lang, app.errors_tab) {
                (Lang::Zh, false) => format!("共 {total} 项，已完成 {done} 项。"),
                (Lang::En, false) => format!("Completed {done} of {total} items."),
                (Lang::Zh, true) => format!("{requests} 次请求中有 {count} 次错误。"),
                (Lang::En, true) => format!("{count} errors in {requests} requests."),
            }
        }
    };
    ui.line(
        headline,
        Line::from(vec![" ▌  ".fg(BLUE), text.fg(TEXT).bold()]),
    );
    let height = if area.height >= 4 { 2 } else { 1 };
    let strip = Rect::new(area.x, area.bottom() - height, area.width, height);
    let third = (strip.width - 2) / 3;
    for i in 0..3 {
        let offset = i * (third + 1);
        let rect = slice(
            strip,
            offset,
            if i == 2 { strip.width - offset } else { third },
        );
        figure(ui, rect, app, s, old.map(|b| &b.summary), i);
    }
}

fn figure(
    ui: &mut Ui,
    area: Rect,
    app: &App,
    current: &Summary,
    baseline: Option<&Summary>,
    slot: u16,
) {
    let t = |zh, en| app.lang.t(zh, en);
    let compact = area.width < 23;
    let (title, color, index) = match (app.errors_tab, slot) {
        (false, 0) => (
            if compact {
                t("完成率", "Done")
            } else {
                t("完成率", "Completion")
            },
            CYAN,
            Some(1),
        ),
        (false, 1) => (t("匹配", "Matched"), BLUE, Some(3)),
        (false, _) => (
            t("错误", "Errors"),
            if current.errors == 0 { GREEN } else { GOLD },
            Some(5),
        ),
        (true, 0) => (
            if compact {
                t("错误率", "Rate")
            } else {
                t("错误率", "Error rate")
            },
            GOLD,
            None,
        ),
        (true, 1) => (t("超时", "Timeout"), BLUE, Some(0)),
        (true, _) => (t("连接", "Connect"), VIOLET, Some(2)),
    };
    let value = |s: &Summary, width: u16| {
        let count = match (app.errors_tab, slot) {
            (false, 0) => return pct(s.completed, s.total),
            (false, 1) => Some(s.matched),
            (false, _) => Some(s.errors),
            (true, 0) => return pct(s.errors, s.requests),
            (true, 1) => s.error_counts.as_ref().map(|v| v.timeout),
            (true, _) => s.error_counts.as_ref().map(|v| v.connect),
        };
        count.map_or_else(|| "—".to_string(), |n| number(n.into(), width, false))
    };
    ui.paint(area, SURFACE);
    let first = slice(row(area, 0), 2, area.width - 3);
    ui.line(row(area, 0), "▌".fg(color));
    ui.line(first, title.fg(TEXT));
    ui.right(
        first,
        value(current, first.width - title.width() as u16 - 1)
            .fg(color)
            .bold(),
    );
    if let Some(index) = index {
        ui.targets.0.push((area, Target::Metric(index)));
    }
    if area.height == 1 {
        return;
    }
    let line = row(first, 1);
    let (caption, amount) = if let Some(old) = baseline {
        let b = if compact {
            "B"
        } else {
            t("基准", "Baseline")
        };
        (b, value(old, line.width - b.width() as u16 - 1))
    } else if slot == 0 {
        let (b, count) = if app.errors_tab {
            (t("错误", "Errors"), current.errors)
        } else {
            (t("已完成", "Done"), current.completed)
        };
        (
            b,
            number(count.into(), line.width - b.width() as u16 - 1, false),
        )
    } else if app.errors_tab {
        let rate = current.error_counts.as_ref().map(|v| {
            pct(
                if slot == 1 { v.timeout } else { v.connect },
                current.errors,
            )
        });
        (t("占错误", "Share"), rate.unwrap_or_else(|| "—".into()))
    } else {
        (
            t("占请求", "Share"),
            pct(
                if slot == 1 {
                    current.matched
                } else {
                    current.errors
                },
                current.requests,
            ),
        )
    };
    ui.line(line, caption.fg(MUTED));
    ui.right(line, amount.fg(MUTED));
}
