//! The live panels: the line of readings at the top of the screen and the
//! system and network panel beside the shells. The numbers come from
//! `muthur_core::system`; this file only draws them.

use crate::theme::{Glyphs, Palette, Role};
use muthur_core::metrics::{format_bytes, format_rate, format_uptime, status_level, StatusLevel};
use muthur_core::system::SystemStats;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::Style;
use std::collections::VecDeque;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Readings kept for the graphs: one per refresh of the core.
const HISTORY: usize = 240;

/// Everything the panels show at one moment.
#[derive(Debug, Default)]
pub struct Readings {
    pub stats: SystemStats,
    /// False until the core has measured for the first time.
    pub measured: bool,
    /// CPU load in percent, oldest first.
    pub cpu: VecDeque<f32>,
    /// Bytes per second in both directions together, oldest first.
    pub traffic: VecDeque<f32>,
    pub date: String,
    pub time: String,
    pub host: String,
    /// Maker's name of the machine; empty when the firmware does not say.
    pub model: String,
}

impl Readings {
    /// Takes a new measurement into the graphs.
    pub fn record(&mut self, stats: SystemStats) {
        self.measured = stats.memory_total > 0;
        if self.measured {
            push(&mut self.cpu, stats.cpu_usage);
            let traffic = stats.network.rx_speed + stats.network.tx_speed;
            push(&mut self.traffic, traffic as f32);
        }
        self.stats = stats;
    }
}

fn push(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
}

/// `text` cut to `width` columns, with `more` marking the cut.
pub fn fit(text: &str, width: usize, more: &str) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let room = width.saturating_sub(more.width());
    let mut used = 0;
    let mut cut = String::new();
    for character in text.chars() {
        used += character.width().unwrap_or(0);
        if used > room {
            break;
        }
        cut.push(character);
    }
    if width >= more.width() {
        cut.push_str(more);
    }
    cut
}

/// The end of `text` when it is too long: for paths, whose end says more.
pub fn fit_end(text: &str, width: usize, more: &str) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let room = width.saturating_sub(more.width());
    let mut used = 0;
    let mut kept = Vec::new();
    for character in text.chars().rev() {
        used += character.width().unwrap_or(0);
        if used > room {
            break;
        }
        kept.push(character);
    }
    let end: String = kept.into_iter().rev().collect();
    if width >= more.width() {
        format!("{more}{end}")
    } else {
        end
    }
}

fn level_role(level: StatusLevel) -> Role {
    match level {
        StatusLevel::Ok => Role::Accent,
        StatusLevel::Warn => Role::Warn,
        StatusLevel::Danger => Role::Danger,
    }
}

fn percent_text(value: f32) -> String {
    format!("{value:.0}%")
}

fn power_text(stats: &SystemStats) -> String {
    match &stats.battery {
        Some(battery) if battery.present => {
            let state = if battery.charging { "+" } else { "" };
            format!("BAT {}%{state}", battery.percent)
        }
        _ => "AC".to_string(),
    }
}

/// One line of readings across the top of the screen. It is always there, so
/// the machine can be watched when the panel is hidden.
pub fn draw_header(
    buffer: &mut Buffer,
    area: Rect,
    readings: &Readings,
    palette: &Palette,
    glyphs: &Glyphs,
) {
    if area.is_empty() {
        return;
    }
    let stats = &readings.stats;
    let mut parts: Vec<(String, Role)> = vec![(" MUTHUR ".into(), Role::Selected)];
    let mut reading = |name: &str, value: String, role: Role| {
        parts.push((format!("  {name} "), Role::Label));
        parts.push((value, role));
    };
    if readings.measured {
        let cpu = level_role(status_level(stats.cpu_usage, 70.0, 90.0));
        let memory = level_role(status_level(stats.memory_percent, 70.0, 90.0));
        reading("CPU", format!("{:>3}", percent_text(stats.cpu_usage)), cpu);
        reading(
            "RAM",
            format!("{:>3}", percent_text(stats.memory_percent)),
            memory,
        );
        let down = format_rate(stats.network.rx_speed);
        let up = format_rate(stats.network.tx_speed);
        reading(
            "NET",
            format!("{}{down} {}{up}", glyphs.down, glyphs.up),
            Role::Text,
        );
        reading("UP", format_uptime(stats.uptime), Role::Text);
        reading("PWR", power_text(stats), Role::Text);
    }

    let mut x = area.x;
    for (text, role) in &parts {
        let room = usize::from(area.right() - x);
        x = buffer
            .set_stringn(x, area.y, text, room, palette.style(*role))
            .0;
    }
    let clock = format!("{}  {} ", readings.host, readings.time);
    let width = clock.width() as u16;
    if area.right() - x > width + 1 {
        let left = area.right() - width;
        let host = format!("{}  ", readings.host);
        buffer.set_string(left, area.y, &host, palette.style(Role::Label));
        buffer.set_string(
            left + host.width() as u16,
            area.y,
            &readings.time,
            palette.style(Role::Accent),
        );
    }
}

/// Draws a graph of `values` (0 to 1, oldest first) ending at the right edge.
/// Each cell is filled from below in the steps the font has.
pub fn draw_graph(
    buffer: &mut Buffer,
    area: Rect,
    values: impl DoubleEndedIterator<Item = f32>,
    style: Style,
    baseline: Style,
    glyphs: &Glyphs,
) {
    if area.is_empty() {
        return;
    }
    let steps_per_cell = glyphs.levels.len() - 1;
    let all_steps = steps_per_cell * usize::from(area.height);
    let mut newest_first = values.rev();
    for column in (area.left()..area.right()).rev() {
        let value = newest_first.next().unwrap_or(0.0);
        let value = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut steps = (value * all_steps as f32).round() as usize;
        for row in (area.top()..area.bottom()).rev() {
            let fill = steps.min(steps_per_cell);
            steps -= fill;
            let lowest = row + 1 == area.bottom();
            if let Some(cell) = buffer.cell_mut((column, row)) {
                if fill == 0 && lowest {
                    // A floor, so an idle machine still shows a graph.
                    cell.set_symbol("_").set_style(baseline);
                } else {
                    cell.set_symbol(glyphs.levels[fill]).set_style(style);
                }
            }
        }
    }
}

/// A column of lines that is written from the top down.
struct Panel<'a> {
    buffer: &'a mut Buffer,
    palette: &'a Palette,
    glyphs: &'a Glyphs,
    left: u16,
    width: u16,
    row: u16,
    bottom: u16,
}

impl Panel<'_> {
    fn rows_left(&self) -> u16 {
        self.bottom.saturating_sub(self.row)
    }

    /// One line: `left` at the left, `right` at the right; `left` gives way.
    fn line(&mut self, left: (&str, Role), right: (&str, Role)) {
        if self.rows_left() == 0 {
            return;
        }
        let width = usize::from(self.width);
        let right_text = fit(right.0, width, self.glyphs.more);
        let room = width.saturating_sub(right_text.width() + usize::from(!right_text.is_empty()));
        let left_text = fit(left.0, room, self.glyphs.more);
        self.buffer
            .set_string(self.left, self.row, &left_text, self.palette.style(left.1));
        let right_x = self.left + self.width - right_text.width() as u16;
        self.buffer
            .set_string(right_x, self.row, &right_text, self.palette.style(right.1));
        self.row += 1;
    }

    /// The first line of a section: its name on a rule, a reading at the end.
    fn heading(&mut self, title: &str, right: (&str, Role)) {
        if self.rows_left() == 0 {
            return;
        }
        let rule = self.glyphs.horizontal.repeat(usize::from(self.width));
        let dim = self.palette.style(Role::AccentDim);
        self.buffer.set_string(self.left, self.row, &rule, dim);
        let title = format!(" {title} ");
        self.buffer.set_stringn(
            self.left + 1,
            self.row,
            &title,
            usize::from(self.width.saturating_sub(1)),
            dim,
        );
        if !right.0.is_empty() {
            let text = format!(" {}", right.0);
            let x = self.left + self.width.saturating_sub(text.width() as u16);
            self.buffer
                .set_string(x, self.row, &text, self.palette.style(right.1));
        }
        self.row += 1;
    }

    /// A bar filled to `share` (0 to 1).
    fn bar(&mut self, share: f32, role: Role) {
        if self.rows_left() == 0 {
            return;
        }
        let share = if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled = (share * f32::from(self.width)).round() as usize;
        let empty = usize::from(self.width) - filled;
        let end = self
            .buffer
            .set_stringn(
                self.left,
                self.row,
                self.glyphs.bar_full.repeat(filled),
                filled,
                self.palette.style(role),
            )
            .0;
        self.buffer.set_string(
            end,
            self.row,
            self.glyphs.bar_empty.repeat(empty),
            self.palette.style(Role::AccentDim),
        );
        self.row += 1;
    }

    fn graph(&mut self, rows: u16, values: impl DoubleEndedIterator<Item = f32>, role: Role) {
        let rows = rows.min(self.rows_left());
        let area = Rect::new(self.left, self.row, self.width, rows);
        draw_graph(
            self.buffer,
            area,
            values,
            self.palette.style(role),
            self.palette.style(Role::AccentDim),
            self.glyphs,
        );
        self.row += rows;
    }
}

/// The system and network panel. Sections that do not fit are left out from
/// the bottom up; the process list takes what is left.
pub fn draw_sidebar(
    buffer: &mut Buffer,
    area: Rect,
    readings: &Readings,
    palette: &Palette,
    glyphs: &Glyphs,
) {
    if area.width < 12 || area.is_empty() {
        return;
    }
    let stats = &readings.stats;
    let roomy = area.height >= 30;
    let mut panel = Panel {
        buffer,
        palette,
        glyphs,
        left: area.x + 1,
        width: area.width - 2,
        row: area.y,
        bottom: area.bottom(),
    };

    // Clock and machine.
    panel.line(
        (&readings.time, Role::Accent),
        (&readings.date, Role::Label),
    );
    let uptime = if readings.measured {
        format!("UP {}", format_uptime(stats.uptime))
    } else {
        String::new()
    };
    panel.line((&readings.host, Role::Text), (&uptime, Role::Label));
    panel.line(
        (&power_text(stats), Role::Label),
        (&readings.model, Role::Label),
    );

    if !readings.measured {
        panel.heading("SYSTEM", ("", Role::Label));
        panel.line(("MEASURING", Role::Label), ("", Role::Label));
        return;
    }

    // Processor.
    if panel.rows_left() >= 3 {
        let level = level_role(status_level(stats.cpu_usage, 70.0, 90.0));
        panel.heading("CPU", (&percent_text(stats.cpu_usage), level));
        let cpu = readings.cpu.iter().map(|percent| percent / 100.0);
        panel.graph(if roomy { 3 } else { 2 }, cpu, Role::Accent);
    }

    // Memory.
    if panel.rows_left() >= 3 {
        let level = level_role(status_level(stats.memory_percent, 70.0, 90.0));
        panel.heading("MEMORY", (&percent_text(stats.memory_percent), level));
        panel.bar(stats.memory_percent / 100.0, level);
        let amount = format!(
            "{} / {}",
            format_bytes(stats.memory_used),
            format_bytes(stats.memory_total)
        );
        panel.line(("USING", Role::Label), (&amount, Role::Text));
    }

    // Storage.
    if panel.rows_left() >= 3 {
        let shown = if roomy { 3 } else { 1 };
        let count = format!("{} VOL", stats.disk.len());
        panel.heading("STORAGE", (&count, Role::Label));
        if stats.disk.is_empty() {
            panel.line(("NO VOLUMES", Role::Label), ("", Role::Label));
        }
        for disk in stats.disk.iter().take(shown) {
            if panel.rows_left() < 2 {
                break;
            }
            let level = level_role(status_level(disk.used_percent, 80.0, 95.0));
            panel.line(
                (&disk.mount_point, Role::Text),
                (&percent_text(disk.used_percent), level),
            );
            panel.bar(disk.used_percent / 100.0, level);
        }
    }

    // Network.
    if panel.rows_left() >= 4 {
        let network = &stats.network;
        let count = match network.interfaces.len() {
            0 => String::new(),
            1 => "1 LINK".to_string(),
            links => format!("{links} LINKS"),
        };
        panel.heading("NETWORK", (&count, Role::Label));
        if network.interfaces.is_empty() {
            panel.line(("NO INTERFACE", Role::Label), ("", Role::Label));
        }
        for interface in network.interfaces.iter().take(2) {
            match &interface.address {
                Some(address) => panel.line((&interface.name, Role::Text), (address, Role::Accent)),
                None => panel.line((&interface.name, Role::Text), ("NO ADDRESS", Role::Label)),
            }
        }
        panel.line(
            ("DOWN", Role::Label),
            (&format_rate(network.rx_speed), Role::Text),
        );
        panel.line(
            ("UP", Role::Label),
            (&format_rate(network.tx_speed), Role::Text),
        );
        if panel.rows_left() > 5 {
            // Scaled to the busiest moment shown, and to 1 KiB/s at least.
            let peak = readings.traffic.iter().copied().fold(1024.0, f32::max);
            let traffic = readings.traffic.iter().map(|rate| rate / peak);
            panel.graph(if roomy { 2 } else { 1 }, traffic, Role::Accent);
        }
    }

    // Processes: whatever is left.
    if panel.rows_left() >= 3 {
        panel.heading("PROCESSES", ("", Role::Label));
        panel.line(("PID     NAME", Role::Label), ("CPU%", Role::Label));
        let rows = usize::from(panel.rows_left());
        for process in stats.processes.iter().take(rows) {
            let level = level_role(status_level(process.cpu_usage, 50.0, 85.0));
            let name = format!("{:<7} {}", process.pid, process.name);
            panel.line(
                (&name, Role::Text),
                (&format!("{:.0}", process.cpu_usage), level),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, GlyphSet, MOTHER};
    use muthur_core::system::{DiskInfo, NetworkInterface, NetworkStats, ProcessInfo};
    use ratatui_core::style::Color;

    const GIB: u64 = 1 << 30;

    fn readings() -> Readings {
        let mut readings = Readings {
            date: "2026.12.30".into(),
            time: "17:15:23".into(),
            host: "nostromo".into(),
            model: "ThinkPad X1".into(),
            ..Readings::default()
        };
        for cpu in [0.0, 50.0, 26.0] {
            readings.record(SystemStats {
                cpu_usage: cpu,
                memory_used: 12 * GIB,
                memory_total: 16 * GIB,
                memory_percent: 75.0,
                processes: (1..=20)
                    .map(|pid| ProcessInfo {
                        pid,
                        name: format!("proc{pid}"),
                        cpu_usage: if pid == 1 { 91.0 } else { 0.4 },
                        memory: 0,
                    })
                    .collect(),
                network: NetworkStats {
                    received: 0,
                    transmitted: 0,
                    rx_speed: 286,
                    tx_speed: 48 * 1024,
                    interfaces: vec![NetworkInterface {
                        name: "enp0s3".into(),
                        address: Some("10.0.2.15".into()),
                    }],
                },
                disk: vec![DiskInfo {
                    name: "/dev/vda".into(),
                    mount_point: "/".into(),
                    total: 100,
                    available: 4,
                    used_percent: 96.0,
                }],
                uptime: 11 * 60,
                battery: None,
            });
        }
        readings
    }

    fn rows(buffer: &Buffer) -> Vec<String> {
        let area = *buffer.area();
        (area.top()..area.bottom())
            .map(|y| {
                (area.left()..area.right())
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    fn sidebar(width: u16, height: u16, set: GlyphSet) -> (Buffer, Vec<String>) {
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        draw_sidebar(&mut buffer, area, &readings(), &palette, Glyphs::of(set));
        let text = rows(&buffer);
        (buffer, text)
    }

    #[test]
    fn the_panel_shows_the_readings_of_the_core() {
        let (buffer, text) = sidebar(30, 40, GlyphSet::Plain);
        let all = text.join("\n");
        for expected in [
            " 17:15:23          2026.12.30",
            " nostromo              UP 11m",
            " AC               ThinkPad X1",
            " ─ CPU ────────────────── 26%",
            " ─ MEMORY ─────────────── 75%",
            " USING    12.0 GiB / 16.0 GiB",
            " ─ STORAGE ──────────── 1 VOL",
            " /                        96%",
            " ─ NETWORK ─────────── 1 LINK",
            " enp0s3             10.0.2.15",
            " DOWN                 286 B/s",
            " UP                  48 KiB/s",
            " ─ PROCESSES ────────────────",
            " PID     NAME            CPU%",
            " 1       proc1             91",
        ] {
            assert!(all.contains(expected), "missing {expected:?} in\n{all}");
        }
        // Three quarters of the memory bar are filled.
        let bar = text.iter().find(|row| row.contains("█░")).unwrap();
        assert_eq!(bar.matches('█').count(), 21);
        assert_eq!(bar.matches('░').count(), 7);

        // What needs attention is coloured: memory at 75 % is a warning, the
        // full disk and the busy process are red.
        let color_of = |needle: &str| {
            let y = text.iter().position(|row| row.contains(needle)).unwrap() as u16;
            buffer[(28, y)].fg
        };
        assert_eq!(color_of("MEMORY"), Color::Indexed(11));
        assert_eq!(color_of(" /  "), Color::Indexed(9));
        assert_eq!(color_of("proc1 "), Color::Indexed(9));
        assert_eq!(color_of("proc2 "), Color::Indexed(10));
    }

    #[test]
    fn the_console_panel_uses_only_glyphs_of_its_font() {
        // The console fonts checked, Latin-2 ones included, share these and no others
        // of the block and line characters.
        let allowed = "─│█░▒_↓↑~";
        let (_, text) = sidebar(30, 40, GlyphSet::Plain);
        for row in &text {
            for character in row.chars() {
                assert!(
                    character.is_ascii() || allowed.contains(character),
                    "{character:?} in {row:?}"
                );
            }
        }
        assert!(text.join("").contains('▒'), "the graph is drawn");
        // The richer screen gets finer steps.
        let (_, rich) = sidebar(30, 40, GlyphSet::Rich);
        assert!(rich.join("").contains('▆'));
    }

    #[test]
    fn a_short_panel_drops_sections_instead_of_overflowing() {
        for height in 0..45 {
            let (_, text) = sidebar(30, height, GlyphSet::Plain);
            assert_eq!(text.len(), usize::from(height));
            let all = text.join("\n");
            if height >= 24 {
                assert!(all.contains("PROCESSES"), "{height} rows:\n{all}");
                assert!(all.contains("NETWORK"), "{height} rows:\n{all}");
            }
            if height >= 6 {
                assert!(all.contains("CPU"), "{height} rows:\n{all}");
            }
        }
        // Too narrow to say anything: nothing is drawn.
        let (_, text) = sidebar(8, 20, GlyphSet::Plain);
        assert!(text.iter().all(String::is_empty));
    }

    #[test]
    fn nothing_is_claimed_before_the_first_measurement() {
        let area = Rect::new(0, 0, 100, 1);
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let glyphs = Glyphs::of(GlyphSet::Plain);
        let mut empty = Readings {
            time: "17:15:23".into(),
            host: "nostromo".into(),
            ..Readings::default()
        };
        empty.record(SystemStats::default());
        let mut buffer = Buffer::empty(area);
        draw_header(&mut buffer, area, &empty, &palette, glyphs);
        let header = rows(&buffer).remove(0);
        assert!(!header.contains('%'), "{header}");
        assert!(header.ends_with("nostromo  17:15:23"), "{header}");
        assert!(empty.cpu.is_empty());

        let side = Rect::new(0, 0, 30, 20);
        let mut buffer = Buffer::empty(side);
        draw_sidebar(&mut buffer, side, &empty, &palette, glyphs);
        let all = rows(&buffer).join("\n");
        assert!(all.contains("MEASURING") && !all.contains("CPU"), "{all}");
    }

    #[test]
    fn the_header_carries_the_readings_and_gives_way_when_narrow() {
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let glyphs = Glyphs::of(GlyphSet::Plain);
        let header = |width| {
            let area = Rect::new(0, 0, width, 1);
            let mut buffer = Buffer::empty(area);
            draw_header(&mut buffer, area, &readings(), &palette, glyphs);
            rows(&buffer).remove(0)
        };
        assert_eq!(
            header(100),
            " MUTHUR   CPU 26%  RAM 75%  NET ↓286 B/s ↑48 KiB/s  UP 11m  PWR AC               nostromo  17:15:23"
        );
        assert_eq!(header(40), " MUTHUR   CPU 26%  RAM 75%  NET ↓286 B/s");
        assert_eq!(header(3), " MU");
    }

    #[test]
    fn graphs_fill_from_the_bottom_and_end_at_the_right() {
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let draw = |set, values: &[f32]| {
            let area = Rect::new(0, 0, 4, 2);
            let mut buffer = Buffer::empty(area);
            let style = palette.style(Role::Accent);
            draw_graph(
                &mut buffer,
                area,
                values.iter().copied(),
                style,
                style,
                Glyphs::of(set),
            );
            rows(&buffer)
        };
        // Two readings: the older empty one and a full one at the right edge.
        assert_eq!(draw(GlyphSet::Plain, &[0.0, 1.0]), ["   █", "___█"]);
        assert_eq!(draw(GlyphSet::Plain, &[0.25, 0.5, 0.75]), ["   ▒", "_▒██"]);
        assert_eq!(draw(GlyphSet::Rich, &[0.25, 0.5, 0.75]), ["   ▄", "_▄██"]);
        assert_eq!(draw(GlyphSet::Rich, &[0.125, 0.3]), ["", "__▂▅"]);
        // More readings than columns: the newest are kept.
        assert_eq!(
            draw(GlyphSet::Plain, &[1.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            ["   █", "___█"]
        );
        // Readings that are not numbers draw nothing.
        assert_eq!(draw(GlyphSet::Plain, &[f32::NAN, 7.0]), ["   █", "___█"]);
    }

    #[test]
    fn long_text_is_cut_to_whole_characters() {
        assert_eq!(fit("short", 10, "~"), "short");
        assert_eq!(fit("Příliš žluťoučký", 8, "~"), "Příliš ~");
        assert_eq!(fit("日本語のテキスト", 7, "…"), "日本語…");
        assert_eq!(fit("abc", 0, "~"), "");
        assert_eq!(fit_end("/home/user/src/muthur", 12, "~"), "~/src/muthur");
        assert_eq!(fit_end("/home", 12, "~"), "/home");
    }
}
