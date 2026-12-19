use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table};
use ratatui::Terminal;

use nox_core::ipc::{send_request, IpcRequest, IpcResponse};
use nox_core::service::ServiceStatus;
use nox_core::sysinfo::{CpuTracker, SystemSnapshot};
use nox_core::{format_bytes, format_uptime, NOX_CODENAME, NOX_NAME, NOX_VERSION};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|a| a == "--version") {
        println!("nox-dash {NOX_VERSION} ({NOX_NAME} TUI Monitor)");
        return Ok(());
    }

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("nox-dash error: {err}");
    }
    Ok(())
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cpu = CpuTracker::new();
    let mut cpu_history: Vec<u64> = vec![0; 60];
    let mut snap = SystemSnapshot::collect(0.0);
    let mut services: Vec<ServiceStatus> = fetch_services();
    let mut selected_svc: usize = 0;
    let mut last_tick = Instant::now();
    let mut status_msg = String::from("q: quit | Up/Down: select service | r: restart | s: stop");

    loop {
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Length(6),
                    Constraint::Min(10),
                    Constraint::Length(2),
                ])
                .split(f.area());

            let header = Paragraph::new(Line::from(vec![
                Span::styled(
                    format!(" ☽ {NOX_NAME} {NOX_VERSION} ({NOX_CODENAME}) "),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "| {} | Kernel {} | Init: {} | Up {}",
                    snap.hostname,
                    snap.kernel,
                    snap.init_system,
                    format_uptime(snap.uptime_secs)
                )),
            ]))
            .block(Block::default().borders(Borders::ALL).title(" System "));
            f.render_widget(header, chunks[0]);

            let top_cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(chunks[1]);

            let spark = Sparkline::default()
                .block(Block::default().borders(Borders::ALL).title(format!(
                    " CPU {:.1}% ({} cores) ",
                    snap.cpu_usage_percent, snap.cpu_cores
                )))
                .data(&cpu_history)
                .max(100)
                .style(Style::default().fg(Color::Cyan));
            f.render_widget(spark, top_cols[0]);

            let mem_pct = snap.memory.used_percent().round().clamp(0.0, 100.0) as u16;
            let mem_gauge = Gauge::default()
                .block(Block::default().borders(Borders::ALL).title(" Memory "))
                .gauge_style(Style::default().fg(Color::Green))
                .percent(mem_pct)
                .label(format!(
                    "{} / {} ({:.1}%)",
                    format_bytes(snap.memory.used_bytes),
                    format_bytes(snap.memory.total_bytes),
                    snap.memory.used_percent()
                ));
            f.render_widget(mem_gauge, top_cols[1]);

            let mid_cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
                .split(chunks[2]);

            let proc_rows: Vec<Row> = snap
                .processes
                .iter()
                .take(15)
                .map(|p| {
                    Row::new(vec![
                        Cell::from(p.pid.to_string()),
                        Cell::from(p.name.clone()),
                        Cell::from(p.state.clone()),
                        Cell::from(format_bytes(p.rss_kb * 1024)),
                    ])
                })
                .collect();
            let proc_table = Table::new(
                proc_rows,
                [
                    Constraint::Length(7),
                    Constraint::Min(14),
                    Constraint::Length(5),
                    Constraint::Length(12),
                ],
            )
            .header(
                Row::new(vec!["PID", "PROCESS", "ST", "RSS"])
                    .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Top Processes "),
            );
            f.render_widget(proc_table, mid_cols[0]);

            let svc_rows: Vec<Row> = services
                .iter()
                .enumerate()
                .map(|(idx, s)| {
                    let style = if idx == selected_svc {
                        Style::default().bg(Color::DarkGray).fg(Color::White)
                    } else {
                        Style::default()
                    };
                    Row::new(vec![
                        Cell::from(s.name.clone()),
                        Cell::from(format!("{:?}", s.state)),
                        Cell::from(s.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())),
                    ])
                    .style(style)
                })
                .collect();
            let svc_table = Table::new(
                svc_rows,
                [
                    Constraint::Min(14),
                    Constraint::Length(11),
                    Constraint::Length(7),
                ],
            )
            .header(
                Row::new(vec!["SERVICE", "STATE", "PID"])
                    .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" nox-init Services "),
            );
            f.render_widget(svc_table, mid_cols[1]);

            let footer = Paragraph::new(format!(" {status_msg}"))
                .style(Style::default().fg(Color::Gray));
            f.render_widget(footer, chunks[3]);
        })?;

        if event::poll(Duration::from_millis(120))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Up => {
                        selected_svc = selected_svc.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        if !services.is_empty() {
                            selected_svc = (selected_svc + 1).min(services.len() - 1);
                        }
                    }
                    KeyCode::Char('r') => {
                        if let Some(svc) = services.get(selected_svc) {
                            let name = svc.name.clone();
                            status_msg = match send_request(&IpcRequest::RestartService {
                                name: name.clone(),
                            }) {
                                Ok(IpcResponse::Ok { message }) => message,
                                Ok(IpcResponse::Error { message }) => format!("Error: {message}"),
                                Err(e) => format!("IPC: {e}"),
                                _ => format!("Restarted {name}"),
                            };
                            services = fetch_services();
                        }
                    }
                    KeyCode::Char('s') => {
                        if let Some(svc) = services.get(selected_svc) {
                            let name = svc.name.clone();
                            status_msg = match send_request(&IpcRequest::StopService {
                                name: name.clone(),
                            }) {
                                Ok(IpcResponse::Ok { message }) => message,
                                Ok(IpcResponse::Error { message }) => format!("Error: {message}"),
                                Err(e) => format!("IPC: {e}"),
                                _ => format!("Stopped {name}"),
                            };
                            services = fetch_services();
                        }
                    }
                    _ => {}
                }
            }
        }

        if last_tick.elapsed() >= Duration::from_millis(900) {
            let pct = cpu.sample_percent();
            cpu_history.push(pct.round() as u64);
            if cpu_history.len() > 60 {
                cpu_history.remove(0);
            }
            snap = SystemSnapshot::collect(pct);
            services = fetch_services();
            last_tick = Instant::now();
        }
    }
    Ok(())
}

fn fetch_services() -> Vec<ServiceStatus> {
    match send_request(&IpcRequest::ListServices) {
        Ok(IpcResponse::Services { services }) => services,
        _ => Vec::new(),
    }
}
