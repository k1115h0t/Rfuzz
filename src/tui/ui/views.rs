use super::*;
use ratatui::widgets::{Cell, LineGauge, Row, Table, Wrap};

impl Ui<'_, '_> {
    pub(super) fn preview(&mut self, r: Rect, t: &Task) {
        if t.playback.is_some() && r.width > 56 {
            self.demo_panel(r, t);
            return;
        }
        let title = clip(&t.label(self.a.lang), r.width.saturating_sub(6));
        let body = self.panel(r, &title, false);
        let (icon, c) = self.status(t);
        let mut lines = vec![Line::from(format!(" {icon} {}", self.t(t.status())).fg(c))];
        if let Some(s) = &t.data {
            lines.push(Line::from(format!(
                " {}  {} / {}     {}  {}",
                self.t(m::DONE),
                number(s.completed),
                number(s.total),
                self.t(m::ERRORS),
                number(s.errors)
            )));
        } else {
            lines.push(Line::from(
                format!(" {}", self.t(m::NEED_FILE)).fg(self.th.warn),
            ));
        }
        let source = match &t.source {
            Source::File(p) => clean(&p.to_string_lossy()),
            _ => self.t(m::READ_ONLY).to_owned(),
        };
        lines.push(Line::from(format!(" {source}").fg(self.th.dim)));
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    }
    pub(super) fn progress(&mut self, r: Rect, s: &super::super::report::Summary) {
        let text = format!(
            " {} / {}  {} ",
            number(s.completed),
            number(s.total),
            pct(s.completed, s.total, self.dash())
        );
        if s.total == 0 || s.completed > s.total {
            self.line(r, text);
            return;
        }
        let ratio = s.completed as f64 / s.total as f64;
        if self.a.ascii {
            let cells = (r.width as usize).saturating_sub(text.len());
            let n = (ratio * cells as f64).round() as usize;
            self.line(
                r,
                vec![
                    "=".repeat(n).fg(self.th.ok),
                    "-".repeat(cells - n).fg(self.th.faint),
                    Span::raw(text),
                ],
            );
        } else {
            let gauge = LineGauge::default()
                .ratio(ratio)
                .label(text)
                .filled_style(Style::new().fg(self.th.ok))
                .unfilled_style(Style::new().fg(self.th.faint));
            self.f.render_widget(gauge, r)
        }
    }
    pub(super) fn metrics(&mut self, r: Rect, t: &Task) {
        if t.live.is_some() {
            if t.tab == Tab::Errors {
                self.live_errors(r, t);
            } else {
                self.live_results(r, t);
            }
            return;
        }
        let Some(s) = t.data.as_ref() else {
            self.line(r, self.t(m::NO_DATA).fg(self.th.dim));
            return;
        };
        let errors = t.tab == Tab::Errors;
        if errors && s.error_counts.is_none() {
            self.line(r, self.t(m::NO_BREAKDOWN).fg(self.th.dim));
            return;
        }
        let [top, summary_line, body] = Layout::vertical([
            Length(u16::from(!self.compact)),
            Length(u16::from(!self.compact && t.playback.is_some())),
            Min(0),
        ])
        .areas(r);
        if !summary_line.is_empty() {
            self.demo_stats(summary_line, t);
        }
        if !top.is_empty() {
            if errors {
                self.line(
                    top,
                    format!(" {}  {}", self.t(m::ERRORS), number(s.errors)).fg(self.th.err),
                );
            } else {
                self.progress(top, s);
            }
        }
        let show_timeline = t.playback.is_some() && !self.compact && body.height >= 15;
        let [body, timeline] = Layout::vertical([
            Min(11),
            Length(if show_timeline {
                body.height.saturating_sub(11).min(10)
            } else {
                0
            }),
        ])
        .areas(body);
        if show_timeline {
            self.timeline(timeline, t, errors)
        }
        let [table, detail] =
            Layout::horizontal([Min(10), Length(if self.wide { 38 } else { 0 })]).areas(body);
        let inside = self.panel(table, self.t(t.tab.label()), true);
        let [_, scroll] = Layout::vertical([Length(1), Min(1)]).areas(inside);
        let inside = Self::data_area(inside, scroll.height, t.len());
        let [_, list] = Layout::vertical([Length(1), Min(1)]).areas(inside);
        let start = if errors { 7 } else { 0 };
        let range = window(t.cursor(), t.len(), list.height);
        let targets = rows(list, range.len());
        let mut values = vec![];
        let bar = table.width >= 47;
        let digits = if table.width >= 72 { 26 } else { 15 };
        for (n, &slot) in range.zip(targets.iter()) {
            let i = start + n;
            let active = t.cursor() == n;
            let v = s.number(i).unwrap_or(0);
            let (_, d) = s.denominator(i);
            let col = if v == 0 {
                self.th.dim
            } else if errors || i == 5 {
                self.th.err
            } else {
                self.th.text
            };
            let mut cells = vec![
                Cell::from(self.mark(active).fg(self.th.accent)),
                Cell::from(self.t(FIELDS[i])),
                Cell::from(Line::from(compact(v, digits).fg(col)).right_aligned()),
                Cell::from(Line::from(pct(v, d, self.dash()).fg(self.th.dim)).right_aligned()),
            ];
            if bar {
                let size = if d > 0 && v <= d {
                    (v as f64 / d as f64 * 10.).round() as usize
                } else {
                    0
                };
                cells.push(Cell::from(self.sym("━", "=").repeat(size).fg(if errors {
                    self.th.err
                } else {
                    self.th.faint
                })));
            }
            let row = Row::new(cells);
            values.push(if active {
                row.style(self.th.selected())
            } else {
                row
            });
            self.bind(slot, Action::Select(n));
        }
        let mut widths = vec![Length(1), Min(9), Length(digits as u16), Length(9)];
        if bar {
            widths.push(Length(10))
        }
        let heading = Row::new(vec![
            Cell::from(""),
            Cell::from(self.t(m::METRIC)),
            Cell::from(Line::from(self.t(m::COUNT)).right_aligned()),
            Cell::from(Line::from(self.t(m::SHARE)).right_aligned()),
        ])
        .style(Style::new().fg(self.th.dim));
        self.f
            .render_widget(Table::new(values, widths).header(heading), inside);
        self.scroll(scroll, t.len(), t.cursor());
        if self.wide {
            let panel = self.panel(detail, self.t(m::DETAIL), false);
            self.detail(panel, t);
        }
    }
    pub(super) fn live_results(&mut self, r: Rect, t: &Task) {
        let Some(live) = &t.live else { return };
        let snap = live.progress.snapshot();
        let extras = live.progress.live_metrics(20);
        let filtered = snap
            .requests
            .saturating_sub(snap.matched.saturating_add(snap.errors));
        let high_hit_warn = !live.warn_dismissed
            && snap.completed >= 500
            && snap.matched * 100 / snap.completed.max(1) > 80;

        let [gauge_row, stats_row, warn_row, body] = Layout::vertical([
            Length(u16::from(!self.compact)),
            Length(u16::from(!self.compact)),
            Length(u16::from(high_hit_warn)),
            Min(4),
        ])
        .areas(r);

        if !gauge_row.is_empty() {
            let summary = super::super::report::Summary {
                total: snap.total as u64,
                completed: snap.completed as u64,
                requests: snap.requests as u64,
                matched: snap.matched as u64,
                filtered: filtered as u64,
                errors: snap.errors as u64,
                skipped: snap.skipped as u64,
                error_counts: None,
            };
            self.progress(gauge_row, &summary);
        }

        if !stats_row.is_empty() {
            if let Some((round, rounds, done, total, reach)) =
                live.precheck.filter(|_| live.phase == crate::engine::run_api::RunPhase::Prechecking)
            {
                self.line(
                    stats_row,
                    format!(
                        " {} {round}/{rounds}  {done}/{total}  ok {reach}",
                        self.t(m::PRECHECKING)
                    )
                    .fg(self.th.info),
                );
            } else {
                let rate = extras.recent_rates.last().copied().unwrap_or(0);
                let [left_s, spark_s] = Layout::horizontal([
                    Min(1),
                    Length(if self.a.ascii || stats_row.width < 80 {
                        0
                    } else {
                        24
                    }),
                ])
                .areas(stats_row);
                let spans = vec![
                    format!(" {} {} ", self.t(m::MATCHED), number(snap.matched as u64))
                        .fg(self.th.ok),
                    format!(" {} {} ", self.t(m::FILTERED), number(filtered as u64)).fg(self.th.dim),
                    format!(" {} {} ", self.t(m::ERRORS), number(snap.errors as u64))
                        .fg(if snap.errors > 0 { self.th.err } else { self.th.dim }),
                    format!(" 2xx {}", extras.status_buckets[0]).fg(self.th.ok),
                    format!(" 3xx {}", extras.status_buckets[1]).fg(self.th.info),
                    format!(" 4xx {}", extras.status_buckets[2]).fg(self.th.warn),
                    format!(" 5xx {}", extras.status_buckets[3]).fg(self.th.bad),
                    format!("  {rate}/s").fg(self.th.accent),
                ];
                self.line(left_s, spans);
                if !spark_s.is_empty() {
                    let start = extras
                        .recent_rates
                        .len()
                        .saturating_sub(spark_s.width as usize);
                    self.f.render_widget(
                        ratatui::widgets::Sparkline::default()
                            .data(&extras.recent_rates[start..])
                            .style(Style::new().fg(self.th.dim)),
                        spark_s,
                    );
                }
            }
        }

        if !warn_row.is_empty() {
            self.line(
                warn_row,
                format!(" ! {}", self.t(m::HIGH_HIT_WARN)).fg(self.th.warn),
            );
        }

        let vis = live.visible_indices();
        let groups = if live.grouped {
            live.grouped_rows()
        } else {
            Vec::new()
        };
        let selected_hit = if live.grouped {
            groups
                .get(t.cursor())
                .and_then(|g| live.hits.get(g.first_hit_index))
        } else {
            vis.get(t.cursor()).and_then(|&i| live.hits.get(i))
        };

        if live.detail_zoom {
            self.live_detail_panel(body, selected_hit, live);
            return;
        }

        let show_right = self.wide && body.width >= 90;
        let [table_area, right_area] = Layout::horizontal([
            Min(30),
            Length(if show_right {
                (body.width * 2 / 5).clamp(36, 56)
            } else {
                0
            }),
        ])
        .areas(body);

        // Left: Hit table (or grouped table)
        let mut title = format!("{} {}", self.t(m::RESULTS), vis.len());
        if live.grouped {
            title.push_str(&format!(" · {} {}", self.t(m::GROUP_HITS), groups.len()));
        }
        if !live.filter_query.is_empty() {
            title.push_str(&format!(" · {}", live.filter_query));
        }
        let inner = self.panel(table_area, &title, !self.a.sidebar);
        let [_, scroll] = Layout::vertical([Length(1), Min(1)]).areas(inner);
        let total_rows = if live.grouped { groups.len() } else { vis.len() };
        let inner = Self::data_area(inner, scroll.height, total_rows);
        let [_, list] = Layout::vertical([Length(1), Min(1)]).areas(inner);
        let range = window(t.cursor(), total_rows, list.height);
        let slots = rows(list, range.len());

        let th = self.th;
        let status_color = move |code: u16| match code {
            200..=299 => th.ok,
            300..=399 => th.info,
            400..=499 => th.warn,
            500..=599 => th.bad,
            _ => th.dim,
        };

        let mut table_rows = Vec::new();
        if live.grouped {
            for (idx, &slot) in range.clone().zip(slots.iter()) {
                let g = &groups[idx];
                let act = idx == t.cursor();
                let ex = live
                    .hits
                    .get(g.first_hit_index)
                    .map(|h| h.record.input.as_str())
                    .unwrap_or("");
                let row = Row::new(vec![
                    Cell::from(self.mark(act).fg(self.th.accent)),
                    Cell::from(Line::from(format!("{}x", g.count)).right_aligned()),
                    Cell::from(
                        Line::from(g.status.to_string().fg(status_color(g.status))).right_aligned(),
                    ),
                    Cell::from(Line::from(compact(g.size as u64, 9)).right_aligned()),
                    Cell::from(Line::from(compact(g.words as u64, 6)).right_aligned()),
                    Cell::from(Line::from(compact(g.lines as u64, 6)).right_aligned()),
                    Cell::from(clip(ex, 28)),
                ]);
                table_rows.push(if act {
                    row.style(self.th.selected())
                } else {
                    row
                });
                self.bind(slot, Action::Select(idx));
            }
            let head = Row::new(["", "N", "Status", "Size", "Words", "Lines", "Example"])
                .style(Style::new().fg(self.th.dim));
            let widths = [
                Length(1),
                Length(6),
                Length(6),
                Length(9),
                Length(6),
                Length(6),
                Min(10),
            ];
            self.f
                .render_widget(Table::new(table_rows, widths).header(head), inner);
        } else {
            for (idx, &slot) in range.clone().zip(slots.iter()) {
                let hit = &live.hits[vis[idx]];
                let r = &hit.record;
                let act = idx == t.cursor();
                let fresh = self.a.now.saturating_duration_since(hit.arrived).as_secs() < 2;
                let badge = if hit.marked {
                    self.sym("★", "+")
                } else if fresh {
                    self.sym("•", ".")
                } else {
                    " "
                };
                let row = Row::new(vec![
                    Cell::from(format!("{}{badge}", self.mark(act)).fg(self.th.accent)),
                    Cell::from(Line::from(hit.seq.to_string().fg(self.th.dim)).right_aligned()),
                    Cell::from(
                        Line::from(r.status.to_string().fg(status_color(r.status))).right_aligned(),
                    ),
                    Cell::from(Line::from(compact(r.size as u64, 9)).right_aligned()),
                    Cell::from(Line::from(compact(r.words as u64, 6)).right_aligned()),
                    Cell::from(Line::from(compact(r.lines as u64, 6)).right_aligned()),
                    Cell::from(Line::from(format!("{}ms", r.time_ms).fg(self.th.dim)).right_aligned()),
                    Cell::from(clip(&r.input, 28)),
                ]);
                table_rows.push(if act {
                    row.style(self.th.selected())
                } else {
                    row
                });
                self.bind(slot, Action::Select(idx));
            }
            let head = Row::new(["", "#", "Status", "Size", "Words", "Lines", "Time", "Input"])
                .style(Style::new().fg(self.th.dim));
            let widths = [
                Length(2),
                Length(5),
                Length(6),
                Length(9),
                Length(6),
                Length(6),
                Length(7),
                Min(10),
            ];
            self.f
                .render_widget(Table::new(table_rows, widths).header(head), inner);
        }
        self.scroll(scroll, total_rows, t.cursor());

        // Right: Detail (top) + Clusters (bottom)
        if !right_area.is_empty() {
            let [detail_area, cluster_area] =
                Layout::vertical([Min(8), Length(10.min(right_area.height / 2))]).areas(right_area);
            self.live_detail_panel(detail_area, selected_hit, live);
            let cinner = self.panel(cluster_area, self.t(m::CLUSTERS), false);
            let crows: Vec<Row> = extras
                .clusters
                .iter()
                .take(cinner.height.saturating_sub(1) as usize)
                .map(|c| {
                    let tag = if c.matched_count == 0 {
                        self.t(m::FILTERED)
                    } else {
                        self.t(m::MATCHED)
                    };
                    Row::new(vec![
                        Cell::from(Line::from(compact(c.count as u64, 7)).right_aligned()),
                        Cell::from(
                            Line::from(c.status.to_string().fg(status_color(c.status)))
                                .right_aligned(),
                        ),
                        Cell::from(Line::from(compact(c.size as u64, 8)).right_aligned()),
                        Cell::from(Line::from(c.words.to_string()).right_aligned()),
                        Cell::from(tag.fg(if c.matched_count > 0 {
                            self.th.ok
                        } else {
                            self.th.dim
                        })),
                    ])
                })
                .collect();
            let chead =
                Row::new(["Count", "Status", "Size", "Words", "State"]).style(Style::new().fg(self.th.dim));
            let cwidths = [Length(7), Length(6), Length(8), Length(6), Min(6)];
            self.f
                .render_widget(Table::new(crows, cwidths).header(chead), cinner);
        }
    }

    fn live_detail_panel(
        &mut self,
        area: Rect,
        hit: Option<&super::super::state::run::HitItem>,
        live: &super::super::state::run::LiveRun,
    ) {
        let tabs = [self.t(m::REQ_TAB), self.t(m::RESP_TAB), self.t(m::INFO_TAB)];
        let title = format!(
            "{}  [{}]",
            self.t(m::DETAIL),
            tabs[live.detail_tab as usize % 3]
        );
        let inner = self.panel(area, &title, false);
        let Some(hit) = hit else {
            self.line(inner, self.t(m::NO_DATA).fg(self.th.dim));
            return;
        };
        let mut lines = Vec::new();
        match live.detail_tab % 3 {
            0 => {
                if let Some(raw) = &hit.raw_request {
                    for (i, l) in raw.lines().enumerate() {
                        lines.push(if i == 0 {
                            Line::from(clean(l).bold())
                        } else {
                            Line::from(clean(l))
                        });
                    }
                } else {
                    lines.push(Line::from(self.t(m::RAW_MISSING).fg(self.th.dim)));
                }
            }
            1 => {
                if let Some(raw) = &hit.raw_response {
                    for (i, l) in raw.lines().enumerate() {
                        lines.push(if i == 0 {
                            Line::from(clean(l).bold())
                        } else {
                            Line::from(clean(l))
                        });
                    }
                } else {
                    lines.push(Line::from(self.t(m::RAW_MISSING).fg(self.th.dim)));
                }
            }
            _ => {
                let r = &hit.record;
                lines.push(Line::from(vec![
                    "URL     ".fg(self.th.dim),
                    clean(&r.url).fg(self.th.text),
                ]));
                lines.push(Line::from(vec![
                    "Input   ".fg(self.th.dim),
                    clean(&r.input).fg(self.th.accent),
                ]));
                lines.push(Line::from(vec![
                    "Metrics ".fg(self.th.dim),
                    format!(
                        "status={} size={} words={} lines={} time={}ms",
                        r.status, r.size, r.words, r.lines, r.time_ms
                    )
                    .fg(self.th.text),
                ]));
                if let Some(loc) = &r.location {
                    lines.push(Line::from(vec![
                        "Loc     ".fg(self.th.dim),
                        clean(loc).fg(self.th.info),
                    ]));
                }
                if let Some(t) = &r.title {
                    lines.push(Line::from(vec![
                        "Title   ".fg(self.th.dim),
                        clean(t).fg(self.th.text),
                    ]));
                }
                if let Some(p) = &hit.raw_saved_path {
                    lines.push(Line::from(vec![
                        "Raw     ".fg(self.th.dim),
                        clean(p).fg(self.th.dim),
                    ]));
                }
                if hit.replayed {
                    lines.push(Line::from(self.t(m::REPLAYED_NOTE).fg(self.th.ok)));
                }
            }
        }
        self.f.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .scroll((live.detail_scroll, 0)),
            inner,
        );
    }

    pub(super) fn live_errors(&mut self, r: Rect, t: &Task) {
        let Some(live) = &t.live else { return };
        let snap = live.progress.snapshot();
        let counts = [
            snap.error_counts.timeout,
            snap.error_counts.dns,
            snap.error_counts.connect,
            snap.error_counts.tls,
            snap.error_counts.redirect,
            snap.error_counts.file_descriptor,
            snap.error_counts.request,
            snap.error_counts.other,
        ];
        let [left, right] = Layout::horizontal([Length(38.min(r.width / 2)), Min(20)]).areas(r);
        let linner = self.panel(left, self.t(m::ERRORS), !self.a.sidebar);
        let slots = rows(linner, 8);
        let cur = t.cursor().min(7);
        for (i, &slot) in slots.iter().enumerate() {
            let act = i == cur;
            if act {
                self.f
                    .render_widget(Block::new().style(self.th.selected()), slot);
            }
            let c = counts[i];
            let pct_s = pct(c as u64, snap.errors as u64, self.dash());
            self.line(
                slot,
                vec![
                    self.mark(act).fg(self.th.accent),
                    format!(" {:<10} ", self.t(FIELDS[7 + i])).fg(if act {
                        self.th.text
                    } else {
                        self.th.dim
                    }),
                    format!("{:>6}  {:>6}", c, pct_s).fg(if c > 0 {
                        self.th.err
                    } else {
                        self.th.dim
                    }),
                ],
            );
            self.bind(slot, Action::Select(i));
        }

        let rtitle = format!("{} · {}", self.t(m::ERRORS), self.t(FIELDS[7 + cur]));
        let rinner = self.panel(right, &rtitle, false);
        let samples = &live.error_samples[cur];
        if samples.is_empty() {
            self.line(rinner, self.t(m::NO_ERRORS).fg(self.th.ok));
            return;
        }
        let mut lines = Vec::new();
        for s in samples.iter().rev().take(rinner.height as usize) {
            lines.push(Line::from(vec![
                format!("+{} ", time(s.at.as_secs())).fg(self.th.dim),
                clean(&s.input).fg(self.th.accent),
                "  ".into(),
                clean(&s.message).fg(self.th.err),
            ]));
        }
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), rinner);
    }

    pub(super) fn detail(&mut self, r: Rect, t: &Task) {
        if t.tab == Tab::Logs {
            if let Some(event) = t.logs.get(t.cursor()) {
                self.line(
                    r,
                    format!(" {}   {}", time(event.elapsed), event.render(self.a.lang)),
                )
            }
            return;
        }
        let Some(s) = &t.data else { return };
        let i = t.cursor() + if t.tab == Tab::Errors { 7 } else { 0 };
        let Some(v) = s.number(i) else { return };
        let (l, d) = s.denominator(i);
        let mut lines = vec![
            Line::from(format!(" {}", self.t(FIELDS[i])).fg(self.th.accent)),
            Line::from(format!(" {}", number(v))),
            Line::from(""),
            Line::from(format!(" {}  {}", self.t(l), pct(v, d, self.dash())).fg(self.th.dim)),
            Line::from(format!(" {} / {}", number(v), number(d))),
        ];
        if t.tab == Tab::Errors && s.errors == 0 {
            lines.push(Line::from(self.t(m::NO_ERRORS).fg(self.th.ok)))
        }
        lines.push(Line::from(""));
        lines.push(Line::from(
            format!(" {}", self.t(m::SOURCE)).fg(self.th.dim),
        ));
        lines.push(Line::from(match &t.source {
            Source::File(p) => clean(&p.to_string_lossy()),
            _ => t.label(self.a.lang),
        }));
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), r);
    }
    pub(super) fn logs(&mut self, r: Rect, t: &Task) {
        let inside = self.panel(r, self.t(m::LOGS), true);
        let [head, body] = Layout::vertical([Length(1), Min(0)]).areas(inside);
        self.line(
            head,
            format!("  +{}     {}", self.t(m::TIME), self.t(m::EVENT)).fg(self.th.dim),
        );
        let range = window(t.cursor(), t.logs.len(), body.height);
        for (i, &slot) in range.clone().zip(rows(body, range.len()).iter()) {
            let event = &t.logs[i];
            let active = i == t.cursor();
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                format!(" +{}   ", time(event.elapsed)).fg(self.th.dim),
                clean(&event.render(self.a.lang)).fg(if event.is_err() {
                    self.th.bad
                } else if event.is_warn() {
                    self.th.warn
                } else {
                    self.th.text
                }),
            ]);
            self.line(
                slot,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(slot, Action::Select(i))
        }
        self.scroll(body, t.logs.len(), t.cursor())
    }
}
