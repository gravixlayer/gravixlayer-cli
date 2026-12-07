// src/output/table.rs — comfy-table builders for each resource type.

use chrono::{DateTime, Utc};
use comfy_table::{
    presets::UTF8_FULL_CONDENSED, Attribute, Cell, Color, ContentArrangement, Table, TableComponent,
};

use crate::api::runtime_pty::PtySession;
use crate::api::types::*;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn apply_style(t: &mut Table, headers: &[&str]) {
    t.load_preset(UTF8_FULL_CONDENSED)
        // ┆ (condensed inner separator) → │ so all vertical lines match
        .set_style(TableComponent::VerticalLines, '│')
        // Single-line header separator (replaces double-line ╞═╪═╡)
        .set_style(TableComponent::HeaderLines, '─')
        .set_style(TableComponent::LeftHeaderIntersection, '├')
        .set_style(TableComponent::MiddleHeaderIntersections, '┼')
        .set_style(TableComponent::RightHeaderIntersection, '┤')
        .set_header(
            headers
                .iter()
                .map(|h| Cell::new(h).add_attribute(Attribute::Bold).fg(Color::Cyan)),
        );
}

/// List tables: expand columns to fill the terminal width.
fn base_table(headers: &[&str]) -> Table {
    let mut t = Table::new();
    t.set_content_arrangement(ContentArrangement::Dynamic);
    apply_style(&mut t, headers);
    t
}

/// Detail / KV tables: size columns to content, never expand to fill terminal.
fn detail_table(headers: &[&str]) -> Table {
    let mut t = Table::new();
    t.set_content_arrangement(ContentArrangement::Disabled);
    apply_style(&mut t, headers);
    t
}

fn status_cell(status: &str) -> Cell {
    let cell = Cell::new(status);
    match status {
        "running" | "active" | "completed" | "healthy" => cell.fg(Color::Green),
        "paused" | "pending" | "starting" | "propagating" | "inactive" | "snapshotting" => {
            cell.fg(Color::Yellow)
        }
        "failed" | "terminated" | "error" | "deleted" | "unhealthy" => cell.fg(Color::Red),
        _ => cell,
    }
}

fn opt_str(o: &Option<String>) -> &str {
    o.as_deref().unwrap_or("—")
}

fn opt_u64(o: Option<u64>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn opt_u32(o: Option<u32>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn opt_u16(o: Option<u16>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn opt_i32(o: Option<i32>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn opt_i64(o: Option<i64>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn opt_f64_1dp(o: Option<f64>) -> String {
    o.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "—".into())
}

/// Format an ISO-8601 timestamp as a human-readable relative time string.
/// Matches the frontend `formatRelativeTime` function.
fn format_relative(ts: Option<&str>) -> String {
    let ts = match ts {
        Some(s) if !s.is_empty() => s,
        _ => return "—".into(),
    };
    let dt = match ts.parse::<DateTime<Utc>>() {
        Ok(d) => d,
        Err(_) => return ts.into(),
    };
    let now = Utc::now();
    let diff = now.signed_duration_since(dt);
    let secs = diff.num_seconds();
    if secs < 0 {
        return "soon".into();
    }
    if secs < 60 {
        return "just now".into();
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    if days < 30 {
        return format!("{days}d ago");
    }
    let months = days / 30;
    if months < 12 {
        return format!("{months}mo ago");
    }
    format!("{}y ago", months / 12)
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

pub fn runtime_row(rt: &Runtime) -> Vec<Cell> {
    vec![
        Cell::new(&rt.runtime_id),
        status_cell(rt.status.as_str()),
        Cell::new(opt_str(&rt.template)),
        Cell::new(opt_str(&rt.cloud)),
        Cell::new(opt_str(&rt.region)),
        Cell::new(
            rt.cpu_count
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
        Cell::new(opt_u64(rt.memory_mb)),
        Cell::new(opt_u64(rt.disk_size_mb)),
        Cell::new(format_relative(rt.started_at.as_deref())),
    ]
}

pub fn runtime_table(runtimes: &[Runtime]) -> Table {
    let mut t = base_table(&[
        "RUNTIME ID",
        "STATUS",
        "TEMPLATE",
        "CLOUD",
        "REGION",
        "vCPU",
        "MEM (MB)",
        "DISK (MB)",
        "STARTED",
    ]);
    for rt in runtimes {
        t.add_row(runtime_row(rt));
    }
    t
}

pub fn runtime_detail_table(rt: &Runtime) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("runtime_id"), Cell::new(&rt.runtime_id)]);
    t.add_row(vec![Cell::new("status"), status_cell(&rt.status)]);
    t.add_row(vec![
        Cell::new("template"),
        Cell::new(opt_str(&rt.template)),
    ]);
    t.add_row(vec![Cell::new("cloud"), Cell::new(opt_str(&rt.cloud))]);
    t.add_row(vec![Cell::new("region"), Cell::new(opt_str(&rt.region))]);
    t.add_row(vec![
        Cell::new("vcpu_count"),
        Cell::new(
            rt.cpu_count
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("memory_mb"),
        Cell::new(opt_u64(rt.memory_mb)),
    ]);
    t.add_row(vec![
        Cell::new("disk_size_mb"),
        Cell::new(opt_u64(rt.disk_size_mb)),
    ]);
    t.add_row(vec![
        Cell::new("ip_address"),
        Cell::new(opt_str(&rt.ip_address)),
    ]);
    t.add_row(vec![
        Cell::new("started_at"),
        Cell::new(format_relative(rt.started_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("timeout_at"),
        Cell::new(opt_str(&rt.timeout_at)),
    ]);
    t.add_row(vec![
        Cell::new("ended_at"),
        Cell::new(opt_str(&rt.ended_at)),
    ]);
    t.add_row(vec![
        Cell::new("internet_access"),
        Cell::new(
            rt.internet_access
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("auto_pause"),
        Cell::new(
            rt.auto_pause
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("idle_pause_seconds"),
        Cell::new(
            rt.idle_pause_seconds
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    if rt.idle_paused == Some(true) {
        t.add_row(vec![Cell::new("idle_paused"), Cell::new("true")]);
    }
    t.add_row(vec![
        Cell::new("ssh_enabled"),
        Cell::new(
            rt.ssh_enabled
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t
}

pub fn runtime_metrics_table(m: &RuntimeMetrics) -> Table {
    let mut t = detail_table(&["METRIC", "VALUE"]);
    t.add_row(vec![
        Cell::new("timestamp"),
        Cell::new(opt_str(&m.timestamp)),
    ]);
    t.add_row(vec![
        Cell::new("cpu_usage (%)"),
        Cell::new(opt_f64_1dp(m.cpu_usage)),
    ]);
    t.add_row(vec![
        Cell::new("memory_usage (MB)"),
        Cell::new(opt_f64_1dp(m.memory_usage)),
    ]);
    t.add_row(vec![
        Cell::new("memory_total (MB)"),
        Cell::new(opt_f64_1dp(m.memory_total)),
    ]);
    t.add_row(vec![
        Cell::new("disk_read (bytes)"),
        Cell::new(opt_i64(m.disk_read)),
    ]);
    t.add_row(vec![
        Cell::new("disk_write (bytes)"),
        Cell::new(opt_i64(m.disk_write)),
    ]);
    t.add_row(vec![
        Cell::new("network_rx (bytes)"),
        Cell::new(opt_i64(m.network_rx)),
    ]);
    t.add_row(vec![
        Cell::new("network_tx (bytes)"),
        Cell::new(opt_i64(m.network_tx)),
    ]);
    t.add_row(vec![
        Cell::new("load_avg_1m"),
        Cell::new(opt_f64_1dp(m.load_avg_1m)),
    ]);
    t.add_row(vec![
        Cell::new("load_avg_5m"),
        Cell::new(opt_f64_1dp(m.load_avg_5m)),
    ]);
    t.add_row(vec![
        Cell::new("load_avg_15m"),
        Cell::new(opt_f64_1dp(m.load_avg_15m)),
    ]);
    t.add_row(vec![
        Cell::new("uptime_seconds"),
        Cell::new(opt_i64(m.uptime_seconds)),
    ]);
    t.add_row(vec![
        Cell::new("process_count"),
        Cell::new(opt_i64(m.process_count)),
    ]);
    t.add_row(vec![
        Cell::new("iowait_percent (%)"),
        Cell::new(opt_f64_1dp(m.iowait_percent)),
    ]);
    t
}

/// Fork result — started children as runtime rows. Per-child failures are
/// printed separately by the caller since they are not `Runtime` records.
pub fn fork_children_table(response: &ForkResponse) -> Table {
    let children: Vec<&Runtime> = response.runtimes().collect();
    let mut t = base_table(&[
        "RUNTIME ID",
        "STATUS",
        "TEMPLATE",
        "CLOUD",
        "REGION",
        "vCPU",
        "MEM (MB)",
        "DISK (MB)",
        "STARTED",
    ]);
    for rt in children {
        t.add_row(runtime_row(rt));
    }
    t
}

pub fn command_table(commands: &[CommandInfo]) -> Table {
    let mut t = base_table(&[
        "PID", "STATUS", "COMMAND", "DIR", "BG", "EXIT", "STARTED", "ENDED",
    ]);
    for cmd in commands {
        t.add_row(vec![
            Cell::new(cmd.pid),
            status_cell(&cmd.status),
            Cell::new(command_display(cmd)),
            Cell::new(if cmd.working_dir.is_empty() {
                "—".into()
            } else {
                cmd.working_dir.clone()
            }),
            Cell::new(if cmd.background { "yes" } else { "no" }),
            Cell::new(opt_i32(cmd.exit_code)),
            Cell::new(format_relative(cmd.started_at.as_deref())),
            Cell::new(format_relative(cmd.ended_at.as_deref())),
        ]);
    }
    t
}

pub fn command_detail_table(cmd: &CommandInfo) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("pid"), Cell::new(cmd.pid)]);
    t.add_row(vec![Cell::new("status"), status_cell(&cmd.status)]);
    t.add_row(vec![Cell::new("command"), Cell::new(command_display(cmd))]);
    t.add_row(vec![
        Cell::new("working_dir"),
        Cell::new(if cmd.working_dir.is_empty() {
            "—".into()
        } else {
            cmd.working_dir.clone()
        }),
    ]);
    t.add_row(vec![
        Cell::new("background"),
        Cell::new(if cmd.background { "yes" } else { "no" }),
    ]);
    t.add_row(vec![
        Cell::new("exit_code"),
        Cell::new(opt_i32(cmd.exit_code)),
    ]);
    t.add_row(vec![
        Cell::new("timed_out"),
        Cell::new(if cmd.timed_out { "yes" } else { "no" }),
    ]);
    t.add_row(vec![
        Cell::new("started_at"),
        Cell::new(format_relative(cmd.started_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("ended_at"),
        Cell::new(format_relative(cmd.ended_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("duration_ms"),
        Cell::new(opt_i64(cmd.duration_ms)),
    ]);
    t
}

/// `command` + `args` rendered the way it was submitted.
fn command_display(cmd: &CommandInfo) -> String {
    if cmd.args.is_empty() {
        cmd.command.clone()
    } else {
        format!("{} {}", cmd.command, cmd.args.join(" "))
    }
}

// ---------------------------------------------------------------------------
// Template
// ---------------------------------------------------------------------------

pub fn template_table(templates: &[Template]) -> Table {
    let mut t = base_table(&[
        "ID",
        "NAME",
        "KIND",
        "VCPU",
        "MEM",
        "DISK",
        "VISIBILITY",
        "STATUS",
        "CREATED",
    ]);
    for tmpl in templates {
        // `is_active` is the launchability fact — the same gate runtime
        // creation applies — so an active row is `ready` even while a
        // newer build is mid-flight; the old artifacts stay launchable
        // until the rebuild lands. Build progress lives in the build
        // views. An unpublished row shows its latest build's status
        // (failed, pending, ...) so the name-holder is visible — and
        // deletable — not silently reserved.
        let status = match (
            tmpl.is_active.unwrap_or(false),
            tmpl.latest_build_status.as_deref(),
        ) {
            (true, _) => "ready",
            (false, s) => s.unwrap_or("-"),
        };
        t.add_row(vec![
            Cell::new(tmpl.canonical_id()),
            Cell::new(opt_str(&tmpl.name)),
            Cell::new(opt_str(&tmpl.kind)),
            Cell::new(opt_u32(tmpl.vcpu_count)),
            Cell::new(opt_u64(tmpl.memory_mb)),
            Cell::new(opt_u64(tmpl.disk_size_mb)),
            Cell::new(opt_str(&tmpl.visibility)),
            Cell::new(status),
            Cell::new(format_relative(tmpl.created_at.as_deref())),
        ]);
    }
    t
}

pub fn template_detail_table(tmpl: &Template) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(tmpl.canonical_id())]);
    t.add_row(vec![Cell::new("name"), Cell::new(opt_str(&tmpl.name))]);
    t.add_row(vec![Cell::new("kind"), Cell::new(opt_str(&tmpl.kind))]);
    t.add_row(vec![
        Cell::new("description"),
        Cell::new(opt_str(&tmpl.description)),
    ]);
    t.add_row(vec![
        Cell::new("vcpu_count"),
        Cell::new(opt_u32(tmpl.vcpu_count)),
    ]);
    t.add_row(vec![
        Cell::new("memory_mb"),
        Cell::new(opt_u64(tmpl.memory_mb)),
    ]);
    t.add_row(vec![
        Cell::new("disk_size_mb"),
        Cell::new(opt_u64(tmpl.disk_size_mb)),
    ]);
    t.add_row(vec![
        Cell::new("visibility"),
        Cell::new(opt_str(&tmpl.visibility)),
    ]);
    t.add_row(vec![
        Cell::new("http_port"),
        Cell::new(opt_u16(tmpl.http_port)),
    ]);
    t.add_row(vec![
        Cell::new("status"),
        status_cell(tmpl.status.as_deref().unwrap_or("—")),
    ]);
    t.add_row(vec![
        Cell::new("framework"),
        Cell::new(opt_str(&tmpl.framework)),
    ]);
    t.add_row(vec![
        Cell::new("python_version"),
        Cell::new(opt_str(&tmpl.python_version)),
    ]);
    t.add_row(vec![
        Cell::new("node_version"),
        Cell::new(opt_str(&tmpl.node_version)),
    ]);
    t.add_row(vec![
        Cell::new("size_mb"),
        Cell::new(opt_f64_1dp(tmpl.size_mb)),
    ]);
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(tmpl.created_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("updated"),
        Cell::new(format_relative(tmpl.updated_at.as_deref())),
    ]);
    t.add_row(vec![Cell::new("cloud"), Cell::new(opt_str(&tmpl.cloud))]);
    t.add_row(vec![Cell::new("region"), Cell::new(opt_str(&tmpl.region))]);
    t.add_row(vec![
        Cell::new("is_active"),
        Cell::new(match tmpl.is_active {
            Some(true) => "true",
            Some(false) => "false",
            None => "—",
        }),
    ]);
    t
}

// ---------------------------------------------------------------------------
// Named snapshots
// ---------------------------------------------------------------------------

pub fn snapshot_table(snapshots: &[Snapshot]) -> Table {
    let mut t = base_table(&[
        "ID", "NAME", "KIND", "STATE", "CLOUD", "REGION", "VCPU", "MEM", "CREATED",
    ]);
    for snap in snapshots {
        t.add_row(vec![
            Cell::new(&snap.id),
            Cell::new(&snap.name),
            Cell::new(opt_str(&snap.kind)),
            status_cell(snap.state.as_deref().unwrap_or("—")),
            Cell::new(opt_str(&snap.cloud)),
            Cell::new(opt_str(&snap.region)),
            Cell::new(opt_u32(snap.vcpu_count)),
            Cell::new(opt_u64(snap.memory_mb)),
            Cell::new(format_relative(snap.created_at.as_deref())),
        ]);
    }
    t
}

pub fn snapshot_detail_table(snap: &Snapshot) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&snap.id)]);
    t.add_row(vec![Cell::new("name"), Cell::new(&snap.name)]);
    t.add_row(vec![Cell::new("kind"), Cell::new(opt_str(&snap.kind))]);
    t.add_row(vec![
        Cell::new("state"),
        status_cell(snap.state.as_deref().unwrap_or("—")),
    ]);
    t.add_row(vec![
        Cell::new("description"),
        Cell::new(opt_str(&snap.description)),
    ]);
    t.add_row(vec![Cell::new("source"), Cell::new(opt_str(&snap.source))]);
    t.add_row(vec![
        Cell::new("is_active"),
        Cell::new(match snap.is_active {
            Some(true) => "true",
            Some(false) => "false",
            None => "—",
        }),
    ]);
    t.add_row(vec![
        Cell::new("distribution_status"),
        Cell::new(opt_str(&snap.distribution_status)),
    ]);
    t.add_row(vec![Cell::new("cloud"), Cell::new(opt_str(&snap.cloud))]);
    t.add_row(vec![Cell::new("region"), Cell::new(opt_str(&snap.region))]);
    t.add_row(vec![
        Cell::new("vcpu_count"),
        Cell::new(opt_u32(snap.vcpu_count)),
    ]);
    t.add_row(vec![
        Cell::new("memory_mb"),
        Cell::new(opt_u64(snap.memory_mb)),
    ]);
    t.add_row(vec![
        Cell::new("disk_size_mb"),
        Cell::new(opt_u64(snap.disk_size_mb)),
    ]);
    t.add_row(vec![
        Cell::new("size_bytes"),
        Cell::new(opt_i64(snap.size_bytes)),
    ]);
    t.add_row(vec![
        Cell::new("source_runtime_id"),
        Cell::new(opt_str(&snap.source_runtime_id)),
    ]);
    t.add_row(vec![
        Cell::new("source_template_id"),
        Cell::new(opt_str(&snap.source_template_id)),
    ]);
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(snap.created_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("updated"),
        Cell::new(format_relative(snap.updated_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("last_used_at"),
        Cell::new(format_relative(snap.last_used_at.as_deref())),
    ]);
    t
}

pub fn build_status_table(s: &TemplateBuildStatus) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("build_id"), Cell::new(&s.build_id)]);
    t.add_row(vec![
        Cell::new("template_id"),
        Cell::new(opt_str(&s.template_id)),
    ]);
    t.add_row(vec![Cell::new("status"), status_cell(&s.status)]);
    t.add_row(vec![Cell::new("phase"), Cell::new(opt_str(&s.phase))]);
    t.add_row(vec![
        Cell::new("progress_percent"),
        Cell::new(opt_i32(s.progress_percent)),
    ]);
    t.add_row(vec![Cell::new("error"), Cell::new(opt_str(&s.error))]);
    t.add_row(vec![Cell::new("message"), Cell::new(opt_str(&s.message))]);
    t.add_row(vec![
        Cell::new("started_at"),
        Cell::new(opt_str(&s.started_at)),
    ]);
    t.add_row(vec![
        Cell::new("completed_at"),
        Cell::new(opt_str(&s.completed_at)),
    ]);
    t
}

// ---------------------------------------------------------------------------
// Agent
// ---------------------------------------------------------------------------

pub fn agent_detail_table(a: &AgentEndpoint) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("agent_id"), Cell::new(&a.agent_id)]);
    t.add_row(vec![Cell::new("name"), Cell::new(opt_str(&a.name))]);
    t.add_row(vec![
        Cell::new("status"),
        status_cell(a.status.as_deref().unwrap_or("—")),
    ]);
    t.add_row(vec![
        Cell::new("dns_status"),
        Cell::new(opt_str(&a.dns_status)),
    ]);
    t.add_row(vec![Cell::new("health"), Cell::new(opt_str(&a.health))]);
    t.add_row(vec![
        Cell::new("framework"),
        Cell::new(opt_str(&a.framework)),
    ]);
    t.add_row(vec![Cell::new("endpoint"), Cell::new(opt_str(&a.endpoint))]);
    t.add_row(vec![
        Cell::new("a2a_endpoint"),
        Cell::new(opt_str(&a.a2a_endpoint)),
    ]);
    t.add_row(vec![
        Cell::new("mcp_endpoint"),
        Cell::new(opt_str(&a.mcp_endpoint)),
    ]);
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(a.created_at.as_deref())),
    ]);
    t
}

pub fn agent_build_status_table(s: &AgentBuildStatusResponse) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("build_id"), Cell::new(&s.build_id)]);
    t.add_row(vec![
        Cell::new("template_id"),
        Cell::new(opt_str(&s.template_id)),
    ]);
    t.add_row(vec![Cell::new("status"), status_cell(&s.status)]);
    t.add_row(vec![Cell::new("phase"), Cell::new(opt_str(&s.phase))]);
    t.add_row(vec![
        Cell::new("progress_percent"),
        Cell::new(opt_i32(s.progress_percent)),
    ]);
    t.add_row(vec![Cell::new("error"), Cell::new(opt_str(&s.error))]);
    t.add_row(vec![Cell::new("message"), Cell::new(opt_str(&s.message))]);
    t.add_row(vec![
        Cell::new("started_at"),
        Cell::new(opt_str(&s.started_at)),
    ]);
    t.add_row(vec![
        Cell::new("completed_at"),
        Cell::new(opt_str(&s.completed_at)),
    ]);
    t
}

// ---------------------------------------------------------------------------
// Billing
// ---------------------------------------------------------------------------

pub fn billing_summary_table(s: &BillingSummary) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![
        Cell::new("period_start"),
        Cell::new(opt_str(&s.period_start)),
    ]);
    t.add_row(vec![
        Cell::new("period_end"),
        Cell::new(opt_str(&s.period_end)),
    ]);
    t.add_row(vec![
        Cell::new("total_runtimes"),
        Cell::new(
            s.total_runtimes
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("active_runtimes"),
        Cell::new(
            s.active_runtimes
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("total_cpu_hours"),
        Cell::new(opt_f64_1dp(s.total_cpu_hours)),
    ]);
    t.add_row(vec![
        Cell::new("total_ram_gb_hours"),
        Cell::new(opt_f64_1dp(s.total_ram_gb_hours)),
    ]);
    t.add_row(vec![
        Cell::new("total_storage_gb_hours"),
        Cell::new(opt_f64_1dp(s.total_storage_gb_hours)),
    ]);
    t.add_row(vec![
        Cell::new("cpu_cost"),
        Cell::new(
            s.cpu_cost
                .map(|v| format!("${:.4}", v))
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("ram_cost"),
        Cell::new(
            s.ram_cost
                .map(|v| format!("${:.4}", v))
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("storage_cost"),
        Cell::new(
            s.storage_cost
                .map(|v| format!("${:.4}", v))
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("total_cost"),
        Cell::new(
            s.total_cost
                .map(|v| format!("${:.4}", v))
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t
}

pub fn billing_history_table(items: &[BillingItem]) -> Table {
    let mut t = base_table(&[
        "RUNTIME ID",
        "SESSION START",
        "DURATION (s)",
        "TOTAL COST",
        "STATUS",
    ]);
    for item in items {
        t.add_row(vec![
            Cell::new(opt_str(&item.runtime_id)),
            Cell::new(opt_str(&item.session_start)),
            Cell::new(
                item.duration_seconds
                    .map(|v| format!("{:.0}", v))
                    .unwrap_or_else(|| "—".into()),
            ),
            Cell::new(
                item.total_cost
                    .map(|v| format!("${:.4}", v))
                    .unwrap_or_else(|| "—".into()),
            ),
            status_cell(item.billing_status.as_deref().unwrap_or("—")),
        ]);
    }
    t
}

pub fn billing_quota_table(q: &BillingQuota) -> Table {
    let mut t = detail_table(&["QUOTA", "CURRENT", "MAX"]);
    t.add_row(vec![
        Cell::new("tier"),
        Cell::new(
            q.tier_display_name
                .as_deref()
                .or(q.tier_name.as_deref())
                .unwrap_or("—"),
        ),
        Cell::new("—"),
    ]);
    t.add_row(vec![
        Cell::new("vcpu"),
        Cell::new(
            q.vcpu_used
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
        Cell::new(
            q.vcpu_limit
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("ram_gb"),
        Cell::new(
            q.ram_mb_used
                .map(|v| format!("{:.1}", v as f64 / 1024.0))
                .unwrap_or_else(|| "—".into()),
        ),
        Cell::new(
            q.ram_gb_limit
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("disk_gb"),
        Cell::new(
            q.disk_mb_used
                .map(|v| format!("{:.1}", v as f64 / 1024.0))
                .unwrap_or_else(|| "—".into()),
        ),
        Cell::new(
            q.disk_gb_limit
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("api_requests_per_min"),
        Cell::new("—"),
        Cell::new(
            q.api_requests_per_min
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("runtime_creation_per_min"),
        Cell::new("—"),
        Cell::new(
            q.runtime_creation_per_min
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t.add_row(vec![
        Cell::new("runtime_lifecycle_per_min"),
        Cell::new("—"),
        Cell::new(
            q.runtime_lifecycle_per_min
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ]);
    t
}

// ---------------------------------------------------------------------------
// Secret Providers
// ---------------------------------------------------------------------------

pub fn provider_table(providers: &[SecretProvider]) -> Table {
    let mut t = base_table(&["ID", "NAME", "TYPE", "SECRETS", "STATUS", "CREATED"]);
    for p in providers {
        let status = if p.is_active { "active" } else { "disabled" };
        t.add_row(vec![
            Cell::new(&p.id),
            Cell::new(&p.name),
            Cell::new(&p.provider_type),
            Cell::new(p.secret_count.to_string()),
            status_cell(status),
            Cell::new(format_relative(p.created_at.as_deref())),
        ]);
    }
    t
}

pub fn provider_detail_table(p: &SecretProvider) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    let status = if p.is_active { "active" } else { "disabled" };
    t.add_row(vec![Cell::new("id"), Cell::new(&p.id)]);
    t.add_row(vec![Cell::new("name"), Cell::new(&p.name)]);
    t.add_row(vec![Cell::new("type"), Cell::new(&p.provider_type)]);
    t.add_row(vec![Cell::new("status"), status_cell(status)]);
    t.add_row(vec![
        Cell::new("secrets"),
        Cell::new(p.secret_count.to_string()),
    ]);
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(p.created_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("updated"),
        Cell::new(format_relative(p.updated_at.as_deref())),
    ]);
    t
}

pub fn secret_table(secrets: &[SecretInfo]) -> Table {
    let mut t = base_table(&["ID", "KEY", "VALUE", "UPDATED"]);
    for s in secrets {
        t.add_row(vec![
            Cell::new(&s.id),
            Cell::new(&s.key),
            Cell::new(s.masked.as_deref().unwrap_or("••••••••")),
            Cell::new(format_relative(s.updated_at.as_deref())),
        ]);
    }
    t
}

// ---------------------------------------------------------------------------
// Network Policies
// ---------------------------------------------------------------------------

pub fn network_policy_table(policies: &[NetworkPolicy]) -> Table {
    let mut t = base_table(&[
        "ID", "NAME", "MODE", "RULES", "DEFAULT", "STATUS", "CREATED",
    ]);
    for p in policies {
        let status = if p.is_active { "active" } else { "disabled" };
        t.add_row(vec![
            Cell::new(&p.id),
            Cell::new(&p.name),
            Cell::new(&p.egress_mode),
            Cell::new(p.rule_count.to_string()),
            Cell::new(if p.is_default { "yes" } else { "no" }),
            status_cell(status),
            Cell::new(format_relative(p.created_at.as_deref())),
        ]);
    }
    t
}

pub fn network_policy_detail_table(p: &NetworkPolicy) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    let status = if p.is_active { "active" } else { "disabled" };
    t.add_row(vec![Cell::new("id"), Cell::new(&p.id)]);
    t.add_row(vec![Cell::new("name"), Cell::new(&p.name)]);
    t.add_row(vec![Cell::new("egress_mode"), Cell::new(&p.egress_mode)]);
    t.add_row(vec![Cell::new("status"), status_cell(status)]);
    t.add_row(vec![
        Cell::new("rules"),
        Cell::new(p.rule_count.to_string()),
    ]);
    t.add_row(vec![
        Cell::new("is_default"),
        Cell::new(if p.is_default { "true" } else { "false" }),
    ]);
    t.add_row(vec![
        Cell::new("is_system"),
        Cell::new(if p.is_system { "true" } else { "false" }),
    ]);
    if let Some(ref desc) = p.description {
        t.add_row(vec![Cell::new("description"), Cell::new(desc)]);
    }
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(p.created_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("updated"),
        Cell::new(format_relative(p.updated_at.as_deref())),
    ]);
    t
}

pub fn network_policy_rule_table(rules: &[NetworkPolicyRule]) -> Table {
    let mut t = base_table(&["ID", "DESTINATION", "PORT", "PROTOCOL", "UPDATED"]);
    for r in rules {
        let port = if r.port == 0 {
            "any".to_string()
        } else {
            r.port.to_string()
        };
        t.add_row(vec![
            Cell::new(&r.id),
            Cell::new(&r.destination),
            Cell::new(port),
            Cell::new(&r.protocol),
            Cell::new(format_relative(r.updated_at.as_deref())),
        ]);
    }
    t
}

// ---------------------------------------------------------------------------
// PTY sessions
// ---------------------------------------------------------------------------

pub fn pty_session_table(sessions: &[PtySession]) -> Table {
    let mut t = base_table(&["SESSION ID", "STATUS", "PID", "SHELL", "SIZE", "CREATED"]);
    for s in sessions {
        t.add_row(vec![
            Cell::new(&s.session_id),
            status_cell(&s.status),
            Cell::new(s.pid.to_string()),
            Cell::new(&s.shell),
            Cell::new(format!("{}x{}", s.cols, s.rows)),
            Cell::new(format_relative(s.created_at.as_deref())),
        ]);
    }
    t
}

// ---------------------------------------------------------------------------
// Storage mounts
// ---------------------------------------------------------------------------

pub fn bucket_table(buckets: &[StorageBucket]) -> Table {
    let mut t = base_table(&[
        "ID", "NAME", "SOURCE", "BUCKET", "REGION", "STATUS", "CREATED",
    ]);
    for b in buckets {
        t.add_row(vec![
            Cell::new(&b.id),
            Cell::new(&b.name),
            Cell::new(&b.source),
            Cell::new(&b.bucket),
            Cell::new(&b.region),
            status_cell(&b.status),
            Cell::new(format_relative(b.created_at.as_deref())),
        ]);
    }
    t
}

pub fn bucket_detail_table(b: &StorageBucket) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&b.id)]);
    t.add_row(vec![Cell::new("name"), Cell::new(&b.name)]);
    t.add_row(vec![Cell::new("source"), Cell::new(&b.source)]);
    t.add_row(vec![Cell::new("provider"), Cell::new(&b.provider)]);
    t.add_row(vec![Cell::new("bucket"), Cell::new(&b.bucket)]);
    if let Some(ref prefix) = b.prefix {
        if !prefix.is_empty() {
            t.add_row(vec![Cell::new("prefix"), Cell::new(prefix)]);
        }
    }
    t.add_row(vec![Cell::new("region"), Cell::new(&b.region)]);
    if let Some(ref ep) = b.endpoint {
        t.add_row(vec![Cell::new("endpoint"), Cell::new(ep)]);
    }
    if let Some(path_style) = b.path_style {
        t.add_row(vec![
            Cell::new("path_style"),
            Cell::new(path_style.to_string()),
        ]);
    }
    if let Some(ref auth_mode) = b.auth_mode {
        if !auth_mode.is_empty() {
            t.add_row(vec![Cell::new("auth_mode"), Cell::new(auth_mode)]);
        }
    }
    t.add_row(vec![Cell::new("status"), status_cell(&b.status)]);
    if !b.error.is_empty() {
        t.add_row(vec![Cell::new("error"), Cell::new(&b.error)]);
    }
    if let Some(ref verify_error) = b.verify_error {
        if !verify_error.is_empty() {
            t.add_row(vec![Cell::new("verify_error"), Cell::new(verify_error)]);
        }
    }
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(b.created_at.as_deref())),
    ]);
    t
}

pub fn mount_table(mounts: &[RuntimeMount]) -> Table {
    let mut t = base_table(&["ID", "KIND", "PATH", "MODE", "STATE"]);
    for m in mounts {
        t.add_row(vec![
            Cell::new(&m.id),
            Cell::new(&m.kind),
            Cell::new(&m.mount_path),
            Cell::new(&m.mode),
            status_cell(&m.state),
        ]);
    }
    t
}

pub fn mount_detail_table(m: &RuntimeMount) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&m.id)]);
    t.add_row(vec![Cell::new("kind"), Cell::new(&m.kind)]);
    t.add_row(vec![Cell::new("path"), Cell::new(&m.mount_path)]);
    t.add_row(vec![Cell::new("mode"), Cell::new(&m.mode)]);
    t.add_row(vec![Cell::new("state"), status_cell(&m.state)]);
    if let Some(ref tid) = m.target_id {
        t.add_row(vec![Cell::new("target"), Cell::new(tid)]);
    }
    if let Some(ref p) = m.provenance {
        t.add_row(vec![Cell::new("provenance"), Cell::new(p)]);
    }
    if !m.error.is_empty() {
        t.add_row(vec![Cell::new("error"), Cell::new(&m.error)]);
    }
    t
}

// ---------------------------------------------------------------------------
// Custom domains
// ---------------------------------------------------------------------------

pub fn domain_verification_table(domains: &[DomainVerification]) -> Table {
    let mut t = base_table(&["ID", "DOMAIN", "STATE", "VERIFIED", "CREATED"]);
    for d in domains {
        t.add_row(vec![
            Cell::new(&d.id),
            Cell::new(&d.domain),
            status_cell(&d.state),
            Cell::new(format_relative(d.verified_at.as_deref())),
            Cell::new(format_relative(d.created_at.as_deref())),
        ]);
    }
    t
}

pub fn domain_verification_detail_table(d: &DomainVerification) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&d.id)]);
    t.add_row(vec![Cell::new("domain"), Cell::new(&d.domain)]);
    t.add_row(vec![Cell::new("state"), status_cell(&d.state)]);
    if let Some(v) = &d.verification {
        t.add_row(vec![
            Cell::new("dns record type"),
            Cell::new(&v.record_type),
        ]);
        t.add_row(vec![Cell::new("dns record name"), Cell::new(&v.name)]);
        t.add_row(vec![Cell::new("dns record value"), Cell::new(&v.value)]);
    }
    t.add_row(vec![
        Cell::new("verified"),
        Cell::new(format_relative(d.verified_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("last checked"),
        Cell::new(format_relative(d.last_checked_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("last seen"),
        Cell::new(format_relative(d.last_seen_at.as_deref())),
    ]);
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(d.created_at.as_deref())),
    ]);
    t
}

pub fn domain_verify_result_table(r: &DomainVerifyResult) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&r.verification.id)]);
    t.add_row(vec![Cell::new("domain"), Cell::new(&r.verification.domain)]);
    t.add_row(vec![Cell::new("state"), status_cell(&r.verification.state)]);
    t.add_row(vec![
        Cell::new("completed"),
        Cell::new(if r.completed { "yes" } else { "no" }),
    ]);
    if !r.completed {
        if let Some(check_error) = r.check_error {
            let guidance = if check_error {
                "the authoritative check itself could not complete — retry"
            } else {
                "the check completed and the token is absent — fix the DNS record"
            };
            t.add_row(vec![Cell::new("diagnosis"), Cell::new(guidance)]);
        }
        if !r.records_seen.is_empty() {
            t.add_row(vec![
                Cell::new("records seen"),
                Cell::new(r.records_seen.join("\n")),
            ]);
        }
    }
    if let Some(v) = &r.verification.verification {
        t.add_row(vec![Cell::new("expected record"), Cell::new(&v.name)]);
        t.add_row(vec![Cell::new("expected value"), Cell::new(&v.value)]);
    }
    t
}

fn route_target_cell(route: &DomainRoute) -> String {
    match &route.target {
        Some(t) => {
            if let (Some(rt), Some(port)) = (&t.runtime_id, t.port) {
                format!("{rt}:{port}")
            } else if let Some(agent) = &t.agent_id {
                agent.clone()
            } else {
                "unbound".to_string()
            }
        }
        None => "unbound".to_string(),
    }
}

pub fn domain_route_table(routes: &[DomainRoute]) -> Table {
    let mut t = base_table(&["ID", "HOSTNAME", "STATE", "TARGET", "REGION", "CREATED"]);
    for r in routes {
        t.add_row(vec![
            Cell::new(&r.id),
            Cell::new(&r.hostname),
            status_cell(&r.state),
            Cell::new(route_target_cell(r)),
            Cell::new(&r.region),
            Cell::new(format_relative(r.created_at.as_deref())),
        ]);
    }
    t
}

pub fn domain_route_detail_table(r: &DomainRoute) -> Table {
    let mut t = detail_table(&["FIELD", "VALUE"]);
    t.add_row(vec![Cell::new("id"), Cell::new(&r.id)]);
    t.add_row(vec![Cell::new("hostname"), Cell::new(&r.hostname)]);
    t.add_row(vec![Cell::new("state"), status_cell(&r.state)]);
    t.add_row(vec![Cell::new("target"), Cell::new(route_target_cell(r))]);
    t.add_row(vec![Cell::new("region"), Cell::new(&r.region)]);
    if let Some(dns) = &r.dns {
        t.add_row(vec![
            Cell::new("dns record type"),
            Cell::new(&dns.record_type),
        ]);
        t.add_row(vec![Cell::new("dns record name"), Cell::new(&dns.name)]);
        t.add_row(vec![Cell::new("dns record value"), Cell::new(&dns.value)]);
    }
    if let Some(err) = &r.last_error {
        t.add_row(vec![Cell::new("last error"), Cell::new(err)]);
    }
    t.add_row(vec![
        Cell::new("created"),
        Cell::new(format_relative(r.created_at.as_deref())),
    ]);
    t
}
