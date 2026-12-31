//! The live panels: the line of readings at the top of the screen and the
//! system and network panel beside the shells. The numbers come from
//! `muthur_core::system`; this file only draws them.

use crate::graphics::{Kind, Picture};
use crate::text::LargeText;
use crate::theme::{Glyphs, Palette, Role};
use muthur_core::metrics::{
    format_bytes, format_rate, format_uptime, lit_dot_count, status_level, StatusLevel,
};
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
    /// Bytes per second received and sent, oldest first.
    pub down: VecDeque<f32>,
    pub up: VecDeque<f32>,
    pub date: String,
    pub time: String,
    pub host: String,
    /// What the firmware says about the machine; empty when it says nothing.
    pub maker: String,
    pub model: String,
    pub chassis: String,
}

impl Readings {
    /// Takes a new measurement into the graphs.
    pub fn record(&mut self, stats: SystemStats) {
        self.measured = stats.memory_total > 0;
        if self.measured {
            push(&mut self.cpu, stats.cpu_usage);
            let traffic = stats.network.rx_speed + stats.network.tx_speed;
            push(&mut self.traffic, traffic as f32);
            push(&mut self.down, stats.network.rx_speed as f32);
            push(&mut self.up, stats.network.tx_speed as f32);
        }
        self.stats = stats;
    }
}

impl Readings {
    /// What is in the red right now: the processor, the memory, the fullest
    /// disk. `None` for what is fine.
    pub fn alerts(&self) -> [Option<String>; 3] {
        let stats = &self.stats;
        let red = |percent, from| status_level(percent, from, from) == StatusLevel::Danger;
        let fullest = stats
            .disk
            .iter()
            .max_by(|a, b| a.used_percent.total_cmp(&b.used_percent));
        [
            red(stats.cpu_usage, 90.0).then(|| format!("PROCESSOR AT {:.0}%", stats.cpu_usage)),
            red(stats.memory_percent, 90.0)
                .then(|| format!("MEMORY AT {:.0}%", stats.memory_percent)),
            fullest
                .filter(|disk| red(disk.used_percent, 95.0))
                .map(|disk| format!("STORAGE {} AT {:.0}%", disk.mount_point, disk.used_percent)),
        ]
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

pub(crate) fn level_role(level: StatusLevel) -> Role {
    match level {
        StatusLevel::Ok => Role::Ok,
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
        // Readings are coming in.
        parts.push(("  LIVE".into(), Role::Ok));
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
pub(crate) struct Panel<'a> {
    pub buffer: &'a mut Buffer,
    pub palette: &'a Palette,
    pub glyphs: &'a Glyphs,
    pub left: u16,
    pub width: u16,
    pub row: u16,
    pub bottom: u16,
    /// Where pictures go, on a screen that shows them: graphs, dots and
    /// bars are then drawn as pictures and their cells stay empty.
    pub pictures: Option<&'a mut Vec<Picture>>,
}

impl Panel<'_> {
    pub fn rows_left(&self) -> u16 {
        self.bottom.saturating_sub(self.row)
    }

    /// One line: `left` at the left, `right` at the right; `left` gives way.
    pub fn line(&mut self, left: (&str, Role), right: (&str, Role)) {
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
    pub fn heading(&mut self, title: &str, right: (&str, Role)) {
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
    pub fn bar(&mut self, share: f32, role: Role) {
        if self.rows_left() == 0 {
            return;
        }
        let share = if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(pictures) = self.pictures.as_deref_mut() {
            pictures.push(Picture {
                area: Rect::new(self.left, self.row, self.width, 1),
                kind: Kind::Bar {
                    share,
                    color: self.palette.color(role),
                    track: self.palette.color(Role::AccentDim),
                },
            });
            self.row += 1;
            return;
        }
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

    pub fn graph(&mut self, rows: u16, values: impl DoubleEndedIterator<Item = f32>, role: Role) {
        let rows = rows.min(self.rows_left());
        let area = Rect::new(self.left, self.row, self.width, rows);
        if let Some(pictures) = self.pictures.as_deref_mut() {
            pictures.push(Picture {
                area,
                kind: Kind::Chart {
                    values: values.collect(),
                    color: self.palette.color(role),
                },
            });
            self.row += rows;
            return;
        }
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

    /// A field of dots, lit from the first in proportion to `percent`: the
    /// memory module of the desktop edition.
    pub fn dots(&mut self, rows: u16, percent: f32, role: Role) {
        let rows = rows.min(self.rows_left());
        if let Some(pictures) = self.pictures.as_deref_mut() {
            // 40 by 8, as the desktop edition's memory field.
            pictures.push(Picture {
                area: Rect::new(self.left, self.row, self.width, rows),
                kind: Kind::Dots {
                    columns: 40,
                    rows: 8,
                    lit: lit_dot_count(percent, 320),
                    color: self.palette.color(role),
                    unlit: self.palette.color(Role::AccentDim),
                },
            });
            self.row += rows;
            return;
        }
        let per_row = usize::from(self.width.div_ceil(2));
        let lit = lit_dot_count(percent, per_row * usize::from(rows));
        for row in 0..rows {
            for column in 0..per_row {
                let on = usize::from(row) * per_row + column < lit;
                let (symbol, role) = match on {
                    true => (self.glyphs.dots[0], role),
                    false => (self.glyphs.dots[1], Role::AccentDim),
                };
                let x = self.left + column as u16 * 2;
                self.buffer
                    .set_string(x, self.row + row, symbol, self.palette.style(role));
            }
        }
        self.row += rows;
    }
}

/// Whether the machine has an address on a network.
fn online(stats: &SystemStats) -> bool {
    stats
        .network
        .interfaces
        .iter()
        .any(|interface| interface.address.is_some())
}

fn network_section(panel: &mut Panel, readings: &Readings, graph_rows: u16, compact: bool) {
    let network = &readings.stats.network;
    let state = match online(&readings.stats) {
        true => ("ONLINE", Role::Ok),
        false => ("OFFLINE", Role::Danger),
    };
    panel.heading("NETWORK", state);
    if network.interfaces.is_empty() {
        panel.line(("NO INTERFACE", Role::Label), ("", Role::Label));
    }
    for interface in network.interfaces.iter().take(if compact { 1 } else { 2 }) {
        match &interface.address {
            Some(address) => panel.line((&interface.name, Role::Text), (address, Role::Accent)),
            None => panel.line((&interface.name, Role::Text), ("NO ADDRESS", Role::Label)),
        }
    }
    if compact {
        // Both directions on one line, where rows are few.
        let down = format!("DOWN {}", format_rate(network.rx_speed));
        let up = format!("UP {}", format_rate(network.tx_speed));
        panel.line((&down, Role::Text), (&up, Role::Text));
    } else {
        panel.line(
            ("DOWN", Role::Label),
            (&format_rate(network.rx_speed), Role::Text),
        );
        panel.line(
            ("UP", Role::Label),
            (&format_rate(network.tx_speed), Role::Text),
        );
    }
    if graph_rows > 0 && panel.rows_left() > graph_rows + 3 && panel.pictures.is_some() {
        // Received above the middle, sent below it, both to the scale of
        // the busiest moment shown and of 1 KiB/s at least.
        let peak = readings
            .down
            .iter()
            .chain(&readings.up)
            .copied()
            .fold(1024.0, f32::max);
        let area = Rect::new(panel.left, panel.row, panel.width, graph_rows);
        let color = panel.palette.color(Role::Accent);
        if let Some(pictures) = panel.pictures.as_deref_mut() {
            pictures.push(Picture {
                area,
                kind: Kind::Mirror {
                    above: readings.down.iter().map(|rate| rate / peak).collect(),
                    below: readings.up.iter().map(|rate| rate / peak).collect(),
                    color,
                },
            });
        }
        panel.row += graph_rows;
    } else if graph_rows > 0 && panel.rows_left() > graph_rows + 3 {
        // Scaled to the busiest moment shown, and to 1 KiB/s at least.
        let peak = readings.traffic.iter().copied().fold(1024.0, f32::max);
        let traffic = readings.traffic.iter().map(|rate| rate / peak);
        panel.graph(graph_rows, traffic, Role::Accent);
    }
}

/// The system panel at the left, in the order of the desktop edition: clock,
/// machine, processor, memory, storage and processes. `with_network` adds the
/// network on screens that have no room for the panel at the right. Sections
/// that do not fit are left out from the bottom up; the process list takes
/// what is left.
pub fn draw_sidebar(
    buffer: &mut Buffer,
    area: Rect,
    readings: &Readings,
    with_network: bool,
    palette: &Palette,
    glyphs: &Glyphs,
    pictures: Option<&mut Vec<Picture>>,
) {
    if area.width < 12 || area.is_empty() {
        return;
    }
    let stats = &readings.stats;
    let pixels = pictures.is_some();
    // Pictures say more in fewer rows than symbols do.
    let roomy = area.height >= if pixels { 20 } else { 30 };
    let large = LargeText {
        glyphs: glyphs.set,
        dot_width: 1,
    };
    // The large clock and the machine's description need a tall panel.
    let described = area.height >= 32;
    let tall = match pixels {
        true => roomy,
        false => described && large.width(&readings.time) + 2 <= area.width,
    };
    let mut panel = Panel {
        buffer,
        palette,
        glyphs,
        left: area.x + 1,
        width: area.width - 2,
        row: area.y,
        bottom: area.bottom(),
        pictures,
    };

    let uptime = if readings.measured {
        format!("UP {}", format_uptime(stats.uptime))
    } else {
        String::new()
    };
    let link = match (readings.measured, online(stats)) {
        (false, _) => ("", Role::Label),
        (true, true) => ("ONLINE", Role::Ok),
        (true, false) => ("OFFLINE", Role::Danger),
    };
    if tall {
        if let Some(pictures) = panel.pictures.as_deref_mut() {
            // The clock in letters three lines high.
            pictures.push(Picture {
                area: Rect::new(panel.left, panel.row, panel.width, 3),
                kind: Kind::Words {
                    text: readings.time.clone(),
                    color: palette.color(Role::Accent),
                },
            });
            panel.row += 3;
        } else {
            let x = panel.left + (panel.width - large.width(&readings.time)) / 2;
            large.draw(
                panel.buffer,
                x,
                panel.row,
                &readings.time,
                palette.style(Role::Accent),
            );
            panel.row += large.rows() + 1;
        }
        panel.line((&readings.date, Role::Text), (&uptime, Role::Label));
        panel.line((&power_text(stats), Role::Label), link);
        if described {
            panel.heading("HARDWARE", ("", Role::Label));
            for (name, value) in [
                ("MFR", &readings.maker),
                ("MDL", &readings.model),
                ("TYPE", &readings.chassis),
            ] {
                let value = if value.is_empty() { "UNKNOWN" } else { value };
                panel.line((name, Role::Label), (value, Role::Text));
            }
        }
    } else {
        panel.line(
            (&readings.time, Role::Accent),
            (&readings.date, Role::Label),
        );
        panel.line((&readings.host, Role::Text), (&uptime, Role::Label));
        panel.line((&power_text(stats), Role::Label), link);
    }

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
        let rows = match (pixels && described, roomy) {
            (true, _) => 4,
            (_, true) => 3,
            _ => 2,
        };
        panel.graph(rows, cpu, Role::Accent);
    }

    // Memory.
    if panel.rows_left() >= 3 {
        let level = level_role(status_level(stats.memory_percent, 70.0, 90.0));
        panel.heading("MEMORY", (&percent_text(stats.memory_percent), level));
        if roomy {
            let rows = if pixels && described { 4 } else { 3 };
            panel.dots(rows, stats.memory_percent, level);
        } else {
            panel.bar(stats.memory_percent / 100.0, level);
        }
        let amount = format!(
            "{} / {}",
            format_bytes(stats.memory_used),
            format_bytes(stats.memory_total)
        );
        panel.line(("USING", Role::Label), (&amount, Role::Text));
    }

    // Storage.
    if panel.rows_left() >= 3 {
        let shown = match (described || !pixels, roomy) {
            (true, true) => 3,
            (false, true) => 2,
            _ => 1,
        };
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

    if with_network && panel.rows_left() >= 4 {
        network_section(&mut panel, readings, if roomy { 2 } else { 1 }, false);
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

/// The top of the panel at the right: the network, then the heading of the
/// assistant. Returns the room below it, which belongs to the assistant.
pub fn draw_right(
    buffer: &mut Buffer,
    area: Rect,
    readings: &Readings,
    ask_focused: bool,
    palette: &Palette,
    glyphs: &Glyphs,
    pictures: Option<&mut Vec<Picture>>,
) -> Rect {
    if area.width < 12 || area.height < 4 {
        return Rect::default();
    }
    let mut panel = Panel {
        buffer,
        palette,
        glyphs,
        left: area.x + 1,
        width: area.width - 2,
        row: area.y,
        bottom: area.bottom(),
        pictures,
    };
    // The assistant keeps most of the panel; a low one has no graph. A
    // picture of the traffic fits where a graph of symbols does not.
    let pixels = panel.pictures.is_some();
    if readings.measured && area.height >= if pixels { 10 } else { 16 } {
        let graph = match (area.height, pixels) {
            (20.., true) | (30.., false) => 3,
            (_, true) => 2,
            _ => 0,
        };
        network_section(&mut panel, readings, graph, area.height < 16);
    }
    draw_ask_heading(&mut panel, ask_focused);
    Rect::new(panel.left, panel.row, panel.width, panel.rows_left())
}

fn draw_ask_heading(panel: &mut Panel, focused: bool) {
    panel.heading("MUTHUR AI", ("", Role::Label));
    if focused {
        // Filled like the title of the focused pane.
        let style = panel.palette.style(Role::Selected);
        panel
            .buffer
            .set_string(panel.left + 1, panel.row - 1, " MUTHUR AI ", style);
    }
}

/// The assistant drawn over the shells, on a screen without the right panel.
/// Returns the room for it below its heading.
pub fn draw_ask_frame(buffer: &mut Buffer, area: Rect, palette: &Palette, glyphs: &Glyphs) -> Rect {
    if area.width < 12 || area.height < 4 {
        return Rect::default();
    }
    for y in area.top()..area.bottom() {
        buffer.set_string(
            area.x,
            y,
            " ".repeat(usize::from(area.width)),
            palette.style(Role::Text),
        );
        buffer.set_string(area.x, y, glyphs.vertical, palette.style(Role::AccentDim));
    }
    let mut panel = Panel {
        buffer,
        palette,
        glyphs,
        left: area.x + 2,
        width: area.width - 3,
        row: area.y,
        bottom: area.bottom(),
        pictures: None,
    };
    draw_ask_heading(&mut panel, true);
    Rect::new(panel.left, panel.row, panel.width, panel.rows_left())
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
            maker: "Lenovo".into(),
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
        draw_sidebar(
            &mut buffer,
            area,
            &readings(),
            true,
            &palette,
            Glyphs::of(set),
            None,
        );
        let text = rows(&buffer);
        (buffer, text)
    }

    #[test]
    fn the_panel_shows_the_readings_of_the_core() {
        let (buffer, text) = sidebar(30, 40, GlyphSet::Plain);
        let all = text.join("\n");
        // The clock is drawn large: 17:15:23.
        assert_eq!(
            text[..5],
            [
                "  █  ███    █  ███   ███ ███",
                " ██    █ █ ██  █   █   █   █",
                "  █    █    █  ███   ███ ███",
                "  █    █ █  █    █ █ █     █",
                " ███   █   ███ ███   ███ ███",
            ]
        );
        for expected in [
            " 2026.12.30            UP 11m",
            " AC                    ONLINE",
            " ─ HARDWARE ─────────────────",
            " MFR                   Lenovo",
            " MDL              ThinkPad X1",
            " TYPE                 UNKNOWN",
            " ─ CPU ────────────────── 26%",
            " ─ MEMORY ─────────────── 75%",
            " USING    12.0 GiB / 16.0 GiB",
            " ─ STORAGE ──────────── 1 VOL",
            " /                        96%",
            " ─ NETWORK ─────────── ONLINE",
            " enp0s3             10.0.2.15",
            " DOWN                 286 B/s",
            " UP                  48 KiB/s",
            " ─ PROCESSES ────────────────",
            " PID     NAME            CPU%",
            " 1       proc1             91",
        ] {
            assert!(all.contains(expected), "missing {expected:?} in\n{all}");
        }
        // Three quarters of the dots of the memory field are lit: 32 of 42.
        let memory = text.iter().position(|row| row.contains("MEMORY")).unwrap();
        let field = text[memory + 1..memory + 4].join("\n");
        assert_eq!(text[memory + 3], " █ █ █ █ ░ ░ ░ ░ ░ ░ ░ ░ ░ ░");
        assert_eq!(field.matches('█').count(), 32);
        assert_eq!(field.matches('░').count(), 10);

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
        draw_sidebar(&mut buffer, side, &empty, true, &palette, glyphs, None);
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
            " MUTHUR   CPU 26%  RAM 75%  NET ↓286 B/s ↑48 KiB/s  UP 11m  PWR AC  LIVE         nostromo  17:15:23"
        );
        assert_eq!(header(40), " MUTHUR   CPU 26%  RAM 75%  NET ↓286 B/s");
        assert_eq!(header(3), " MU");
    }

    #[test]
    fn only_what_is_in_the_red_raises_an_alert() {
        // The readings of the tests: processor 26 %, memory 75 %, disk 96 %.
        let mut readings = readings();
        assert_eq!(
            readings.alerts(),
            [None, None, Some("STORAGE / AT 96%".to_string())]
        );
        readings.stats.cpu_usage = 90.0;
        readings.stats.memory_percent = 93.4;
        readings.stats.disk[0].used_percent = 94.9;
        assert_eq!(
            readings.alerts(),
            [
                Some("PROCESSOR AT 90%".to_string()),
                Some("MEMORY AT 93%".to_string()),
                None
            ]
        );
    }

    #[test]
    fn the_right_panel_shows_the_network_above_the_assistant() {
        let area = Rect::new(0, 0, 36, 30);
        let mut buffer = Buffer::empty(area);
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let glyphs = Glyphs::of(GlyphSet::Plain);
        let room = draw_right(&mut buffer, area, &readings(), true, &palette, glyphs, None);
        let text = rows(&buffer);
        assert_eq!(text[0], " ─ NETWORK ───────────────── ONLINE");
        assert_eq!(text[1], " enp0s3                   10.0.2.15");
        assert_eq!(text[3], " UP                        48 KiB/s");
        assert_eq!(text[7], " ─ MUTHUR AI ──────────────────────");
        assert_eq!(room, Rect::new(1, 8, 34, 22));
        // The heading is filled while the assistant has the keys.
        assert_eq!(buffer[(3, 7)].bg, Color::Indexed(2));
        assert_eq!(buffer[(3, 0)].bg, Color::Reset);

        // A low panel is the assistant's alone; no address means offline.
        let low = Rect::new(0, 0, 36, 10);
        let mut buffer = Buffer::empty(low);
        let mut offline = readings();
        offline.stats.network.interfaces[0].address = None;
        let room = draw_right(&mut buffer, low, &offline, false, &palette, glyphs, None);
        assert_eq!(rows(&buffer)[0], " ─ MUTHUR AI ──────────────────────");
        assert_eq!(room, Rect::new(1, 1, 34, 9));
        let tall = Rect::new(0, 0, 36, 20);
        let mut buffer = Buffer::empty(tall);
        draw_right(&mut buffer, tall, &offline, false, &palette, glyphs, None);
        assert_eq!(rows(&buffer)[0], " ─ NETWORK ──────────────── OFFLINE");
        assert_eq!(buffer[(30, 0)].fg, Color::Indexed(9));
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
