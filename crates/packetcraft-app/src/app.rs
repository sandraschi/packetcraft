//! PacketCraft L3 Native Desktop Studio (`eframe` / `egui` 0.37).

use crate::subapps;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use packetcraft_core::{
    analyze_latency, calculate_tail_fanout, default_db_path, diff_json_payloads,
    export_openapi_spec, generate_client_code, validate_mcp_frame, HttpMethod, LiveResponse,
    PacketEngine, SendPolicy, APP_VERSION,
};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

const HELP_MD: &str = include_str!("../../../HELP.md");
const ATTRIBUTION_MD: &str = include_str!("../../../ATTRIBUTION.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLocale {
    En,
    De,
}

impl AppLocale {
    pub fn label(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Composer,
    McpDissector,
    JsonDiff,
    LatencyLab,
    CodeForge,
    Chat,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    GetStarted,
    ComposerEnv,
    McpJsonRpc,
    DiffContracts,
    CliMcp,
    TechnicalInfo,
}

pub struct PacketCraftApp {
    pub engine: PacketEngine,
    pub db_path: PathBuf,
    pub page: Page,
    pub subpage: usize,
    pub locale: AppLocale,
    pub dark_mode: bool,
    pub zoom_factor: f32,
    pub status_line: String,
    // Workbench 1: Composer
    pub selected_request_id: String,
    pub new_req_id: String,
    pub new_req_name: String,
    pub new_req_method: String,
    pub new_req_url: String,
    pub env_key_input: String,
    pub env_val_input: String,
    /// Result of the last real send (Ok) or why it failed (Err).
    pub live_result: Option<Result<LiveResponse, String>>,
    /// A real send running on a worker thread.
    pub live_pending: Option<Receiver<Result<LiveResponse, String>>>,
    // Workbench 2: MCP Dissector
    pub mcp_frame_input: String,
    // Workbench 3: JSON Diff & Contracts
    pub diff_baseline: String,
    pub diff_candidate: String,
    pub contract_pointers_csv: String,
    // Workbench 4: Latency Lab
    pub latency_sla_ms: f64,
    pub fanout_services: usize,
    pub fanout_rps: f64,
    // Workbench 5: Code Forge
    pub codegen_target: String,
    // Workbench 6: Assistant & Modals
    pub chat_input: String,
    pub chat_history: Vec<(String, String)>,
    pub help_tab: HelpTab,
    pub show_palette: bool,
    pub palette_query: String,
    pub show_shortcuts: bool,
    pub show_licenses: bool,
    pub show_about: bool,
}

impl Default for PacketCraftApp {
    fn default() -> Self {
        Self::with_db_path(default_db_path())
    }
}

impl PacketCraftApp {
    pub fn with_db_path(db_path: PathBuf) -> Self {
        let engine = PacketEngine::open_or_seed(&db_path).unwrap_or_default();
        Self {
            engine,
            db_path,
            page: Page::Composer,
            subpage: 0,
            locale: AppLocale::En,
            dark_mode: true,
            zoom_factor: 1.0,
            status_line: format!("PacketCraft v{APP_VERSION} ready -- 4 seeded fleet endpoints"),
            selected_request_id: "req_health".into(),
            new_req_id: "req_custom".into(),
            new_req_name: "Custom Endpoint".into(),
            new_req_method: "GET".into(),
            new_req_url: "{{base_url}}/api/v1/status".into(),
            env_key_input: "base_url".into(),
            env_val_input: "http://127.0.0.1:10705".into(),
            live_result: None,
            live_pending: None,
            mcp_frame_input: r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"packet_status","description":"Check status","inputSchema":{"type":"object"}}]}}"#.into(),
            diff_baseline: r#"{"version":1,"service":"advanced-memory-mcp","auth":{"enabled":true}}"#.into(),
            diff_candidate: r#"{"version":2,"service":"advanced-memory-mcp","region":"eu-central-vienna"}"#.into(),
            contract_pointers_csv: "/version,/service".into(),
            latency_sla_ms: 15.0,
            fanout_services: 8,
            fanout_rps: 250.0,
            codegen_target: "rust_reqwest".into(),
            chat_input: String::new(),
            chat_history: vec![(
                "PacketCraft".into(),
                "no model selected -- connect an MCP client or local Ollama endpoint to inspect API contracts and protocol frames.".into(),
            )],
            help_tab: HelpTab::GetStarted,
            show_palette: false,
            palette_query: String::new(),
            show_shortcuts: false,
            show_licenses: false,
            show_about: false,
        }
    }

    pub fn goto(&mut self, page: Page, sub: usize) {
        self.page = page;
        self.subpage = sub;
    }

    fn persist(&mut self) {
        let _ = self.engine.save_db(&self.db_path);
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let theme = if self.dark_mode {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        let mut style = (*ctx.style_of(theme)).clone();
        if self.dark_mode {
            style.visuals.override_text_color = Some(Color32::from_rgb(241, 245, 249));
            style.visuals.panel_fill = Color32::from_rgb(15, 23, 42);
        } else {
            style.visuals.override_text_color = Some(Color32::from_rgb(15, 23, 42));
            style.visuals.panel_fill = Color32::from_rgb(248, 250, 252);
        }
        ctx.set_style_of(theme, style);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let zoom_delta = ctx.input(|i| {
            if i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if zoom_delta.abs() > 0.1 {
            let step = if zoom_delta > 0.0 { 0.1 } else { -0.1 };
            self.zoom_factor = (self.zoom_factor + step).clamp(0.75, 1.75);
            ctx.set_zoom_factor(self.zoom_factor);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.goto(Page::Help, 0);
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K)) {
            self.show_palette = !self.show_palette;
        }
    }

    pub fn render_menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Save Collection to SQLite").clicked() {
                    self.persist();
                    self.status_line = format!("Saved to {}", self.db_path.display());
                    ui.close();
                }
                if ui.button("Reset Vienna Fleet Seed").clicked() {
                    self.engine = PacketEngine::vienna_fleet_seed();
                    self.persist();
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Load MCP Initialize Preset").clicked() {
                    self.mcp_frame_input = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2026-07-28"}}"#.into();
                    self.goto(Page::McpDissector, 0);
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                if ui.button("Dark").clicked() {
                    self.dark_mode = true;
                    ui.close();
                }
                if ui.button("Light").clicked() {
                    self.dark_mode = false;
                    ui.close();
                }
                ui.separator();
                if ui.button("English").clicked() {
                    self.locale = AppLocale::En;
                    ui.close();
                }
                if ui.button("Deutsch").clicked() {
                    self.locale = AppLocale::De;
                    ui.close();
                }
            });
            ui.menu_button("Insert", |ui| {
                for (id, label) in [
                    ("req_health", "Select: Fleet Memory Health"),
                    ("req_ollama_tags", "Select: Ollama Local Models"),
                    ("req_mcp_init", "Select: MCP 2026-07-28 Handshake"),
                    ("req_yahboom_telemetry", "Select: Yahboom Rover Telemetry"),
                ] {
                    if ui.button(label).clicked() {
                        self.selected_request_id = id.into();
                        self.goto(Page::Composer, 0);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Modify", |ui| {
                if ui.button("Environment Variables Vault").clicked() {
                    self.goto(Page::Composer, 1);
                    ui.close();
                }
            });
            ui.menu_button("Commands", |ui| {
                if ui.button("Validate MCP 2026-07-28 Frame").clicked() {
                    self.goto(Page::McpDissector, 0);
                    ui.close();
                }
                if ui.button("Run Structural JSON Diff").clicked() {
                    self.goto(Page::JsonDiff, 0);
                    ui.close();
                }
                if ui.button("Export Rust reqwest Client").clicked() {
                    self.codegen_target = "rust_reqwest".into();
                    self.goto(Page::CodeForge, 0);
                    ui.close();
                }
            });
            ui.menu_button("Window", |ui| {
                for (label, p, s) in [
                    ("Composer & Collections", Page::Composer, 0),
                    ("MCP & JSON-RPC Dissector", Page::McpDissector, 0),
                    ("JSON Diff & Contracts", Page::JsonDiff, 0),
                    ("Latency & Percentile Lab", Page::LatencyLab, 0),
                    ("Polyglot Code & OpenAPI", Page::CodeForge, 0),
                    ("Chat", Page::Chat, 0),
                    ("Help (F1)", Page::Help, 0),
                ] {
                    if ui.button(label).clicked() {
                        self.goto(p, s);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Command Palette (Ctrl+K)").clicked() {
                    self.show_palette = true;
                    ui.close();
                }
                if ui.button("Keyboard Shortcuts").clicked() {
                    self.show_shortcuts = true;
                    ui.close();
                }
                if ui.button("Documentation (F1)").clicked() {
                    self.goto(Page::Help, 0);
                    ui.close();
                }
                if ui.button("Licenses").clicked() {
                    self.show_licenses = true;
                    ui.close();
                }
                if ui.button("About PacketCraft").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme_lbl = if self.dark_mode { "Light" } else { "Dark" };
                if ui.button(theme_lbl).clicked() {
                    self.dark_mode = !self.dark_mode;
                }
                let loc_lbl = self.locale.label();
                if ui.button(loc_lbl).clicked() {
                    self.locale = match self.locale {
                        AppLocale::En => AppLocale::De,
                        AppLocale::De => AppLocale::En,
                    };
                }
                ui.label(format!(
                    "Requests: {} | Env Vars: {}",
                    self.engine.requests.len(),
                    self.engine.env_vars.len()
                ));
            });
        });
        let _ = ctx;
    }

    pub fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading("PacketCraft");
        ui.small("API & MCP Protocol Studio");
        ui.separator();

        for wb in subapps::registry() {
            let subs = wb.subpages();
            let has_active = subs
                .iter()
                .any(|sp| sp.page == self.page && sp.sub == self.subpage);
            egui::CollapsingHeader::new(RichText::new(wb.title(self.locale)).strong())
                .id_salt(wb.id())
                .default_open(has_active || wb.id() == "composer")
                .show(ui, |ui| {
                    for sp in subs {
                        let active = self.page == sp.page && self.subpage == sp.sub;
                        if ui.selectable_label(active, sp.label(self.locale)).clicked() {
                            self.goto(sp.page, sp.sub);
                        }
                    }
                });
        }
    }

    pub fn render_page(&mut self, ui: &mut egui::Ui) {
        match self.page {
            Page::Composer => self.render_composer(ui),
            Page::McpDissector => self.render_mcp_dissector(ui),
            Page::JsonDiff => self.render_json_diff(ui),
            Page::LatencyLab => self.render_latency_lab(ui),
            Page::CodeForge => self.render_code_forge(ui),
            Page::Chat => self.render_chat(ui),
            Page::Help => self.render_help_view(ui),
        }
    }

    fn render_composer(&mut self, ui: &mut egui::Ui) {
        let green = Color32::from_rgb(34, 197, 94);
        let red = Color32::from_rgb(239, 68, 68);

        ui.heading("1. Request Composer & Collection Vault");
        ui.horizontal_wrapped(|ui| {
            ui.label("Endpoint:");
            let req_list: Vec<(String, String, String)> = self
                .engine
                .requests
                .iter()
                .map(|r| (r.id.clone(), r.method.as_str().to_string(), r.name.clone()))
                .collect();
            for (id, m, name) in req_list {
                if ui
                    .selectable_label(self.selected_request_id == id, format!("[{m}] {name}"))
                    .clicked()
                {
                    self.selected_request_id = id;
                }
            }
        });
        ui.separator();

        if self.subpage == 1 {
            ui.columns(2, |cols| {
                cols[0].group(|ui| {
                    ui.strong("Add / Upsert Endpoint in Collection");
                    ui.horizontal(|ui| {
                        ui.label("ID:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_req_id)
                                .hint_text("Request ID")
                                .desired_width(110.0),
                        );
                        ui.label("Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_req_name)
                                .hint_text("Endpoint Name")
                                .desired_width(130.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_label("HTTP Method")
                            .selected_text(&self.new_req_method)
                            .show_ui(ui, |ui| {
                                for m in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                                    ui.selectable_value(&mut self.new_req_method, m.into(), m);
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_req_url)
                                .hint_text("URL template e.g. {{base_url}}/api")
                                .desired_width(220.0),
                        );
                    });
                    if ui.button("Save Endpoint").clicked() {
                        if let Some(m) = HttpMethod::parse(&self.new_req_method) {
                            if self
                                .engine
                                .upsert_request(
                                    &self.new_req_id,
                                    &self.new_req_name,
                                    m,
                                    &self.new_req_url,
                                    "",
                                    200,
                                )
                                .is_ok()
                            {
                                self.selected_request_id = self.new_req_id.clone();
                                self.persist();
                            }
                        }
                    }
                });

                cols[1].group(|ui| {
                    ui.strong("Environment Variables ({{key}})");
                    for (k, v) in &self.engine.env_vars {
                        ui.monospace(format!("{{{{{k}}}}} = {v}"));
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.env_key_input)
                                .hint_text("Variable Key")
                                .desired_width(100.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.env_val_input)
                                .hint_text("Variable Value")
                                .desired_width(160.0),
                        );
                        if ui.button("Set Variable").clicked()
                            && !self.env_key_input.trim().is_empty()
                        {
                            self.engine.env_vars.insert(
                                self.env_key_input.trim().to_string(),
                                self.env_val_input.clone(),
                            );
                            self.persist();
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }

        if let Some(rx) = &self.live_pending {
            if let Ok(res) = rx.try_recv() {
                self.status_line = match &res {
                    Ok(l) => format!(
                        "Live send: HTTP {} in {:.1} ms",
                        l.status_code, l.latency_ms
                    ),
                    Err(e) => format!("Live send failed: {e}"),
                };
                self.live_result = Some(res);
                self.live_pending = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        ui.horizontal_wrapped(|ui| {
            let busy = self.live_pending.is_some();
            if ui
                .add_enabled(!busy, egui::Button::new("Send for real"))
                .on_hover_text(
                    "Really sends the selected request. Loopback hosts only unless PACKETCRAFT_ALLOWED_HOSTS is set. No redirects, 5 s timeout.",
                )
                .clicked()
            {
                let engine = self.engine.clone();
                let id = self.selected_request_id.clone();
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let r = engine
                        .send_request(&id, 1, &SendPolicy::from_env())
                        .map_err(|e| e.to_string());
                    let _ = tx.send(r);
                });
                self.live_pending = Some(rx);
                self.status_line = "Sending...".into();
            }
            if busy {
                ui.label("sending...");
            }
            ui.weak("The panel below is the OFFLINE simulation (mock response). The live result follows it.");
        });
        match &self.live_result {
            Some(Ok(l)) => {
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!("LIVE {} {}", l.method, l.resolved_url));
                        let col = if l.assertions_passed { green } else { red };
                        ui.colored_label(
                            col,
                            format!("HTTP {} ({:.1} ms)", l.status_code, l.latency_ms),
                        );
                    });
                    for note in &l.assertion_notes {
                        let col = if note.starts_with("PASS") { green } else { red };
                        ui.colored_label(col, note);
                    }
                    ui.monospace(
                        serde_json::to_string_pretty(&l.response_body).unwrap_or_default(),
                    );
                });
            }
            Some(Err(e)) => {
                ui.colored_label(red, format!("Live send failed: {e}"));
            }
            None => {}
        }
        ui.add_space(6.0);

        if let Ok(sim) = self.engine.simulate_request(&self.selected_request_id) {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!(
                        "SIMULATED (offline) {} {}",
                        sim.method, sim.resolved_url
                    ));
                    ui.colored_label(
                        green,
                        format!("HTTP {} ({:.1} ms)", sim.status_code, sim.latency_ms),
                    );
                });
                ui.separator();
                ui.strong("Contract & JSONPointer Assertions:");
                for note in &sim.assertion_notes {
                    let col = if note.starts_with("PASS") { green } else { red };
                    ui.colored_label(col, note);
                }
                ui.add_space(4.0);
                ui.strong("Response Payload:");
                let pretty = serde_json::to_string_pretty(&sim.response_body).unwrap_or_default();
                ui.monospace(pretty);
            });
        }
    }

    fn render_mcp_dissector(&mut self, ui: &mut egui::Ui) {
        let green = Color32::from_rgb(34, 197, 94);
        let amber = Color32::from_rgb(245, 158, 11);
        let red = Color32::from_rgb(239, 68, 68);

        ui.heading("2. MCP 2026-07-28 & JSON-RPC 2.0 Frame Dissector");
        if self.subpage == 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label("Generate Standard Frame:");
                if ui.button("initialize request").clicked() {
                    self.mcp_frame_input = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2026-07-28","capabilities":{},"clientInfo":{"name":"packetcraft","version":"0.2.0"}}}"#.into();
                }
                if ui.button("tools/list response").clicked() {
                    self.mcp_frame_input = r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"packet_status","description":"Get engine status","inputSchema":{"type":"object","properties":{}}}]}}"#.into();
                }
                if ui.button("notifications/initialized").clicked() {
                    self.mcp_frame_input =
                        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.into();
                }
            });
        }
        ui.separator();

        ui.add(
            egui::TextEdit::multiline(&mut self.mcp_frame_input)
                .hint_text("Paste JSON-RPC 2.0 or MCP 2026-07-28 frame...")
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(6),
        );

        let report = validate_mcp_frame(&self.mcp_frame_input);
        ui.add_space(6.0);
        ui.group(|ui| {
            let col = if report.valid { green } else { red };
            ui.colored_label(
                col,
                format!(
                    "Verdict: {} | JSON-RPC: {} | Kind: {} | Method/State: {} | Tools Inspected: {}",
                    if report.valid { "VALID MCP FRAME" } else { "INVALID FRAME" },
                    report.jsonrpc_version,
                    report.frame_kind,
                    report.method_or_status,
                    report.tool_count
                ),
            );
            for err in &report.errors {
                ui.colored_label(red, format!("[ERROR] {err}"));
            }
            for warn in &report.warnings {
                ui.colored_label(amber, format!("[WARN] {warn}"));
            }
        });
    }

    fn render_json_diff(&mut self, ui: &mut egui::Ui) {
        let green = Color32::from_rgb(34, 197, 94);
        let amber = Color32::from_rgb(245, 158, 11);
        let red = Color32::from_rgb(239, 68, 68);

        ui.heading("3. Structural JSONPointer Diff & Contract Verifier");
        ui.separator();

        if self.subpage == 1 {
            ui.group(|ui| {
                ui.strong("Required JSONPointer Contract Assertions (comma-separated)");
                ui.add(
                    egui::TextEdit::singleline(&mut self.contract_pointers_csv)
                        .hint_text("JSONPointers e.g. /version,/service")
                        .desired_width(340.0),
                );
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&self.diff_candidate) {
                    for ptr in self
                        .contract_pointers_csv
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if let Some(found) = val.pointer(ptr) {
                            ui.colored_label(green, format!("[PASS] {ptr} = {found}"));
                        } else {
                            ui.colored_label(
                                red,
                                format!("[FAIL] {ptr} missing in Candidate JSON"),
                            );
                        }
                    }
                }
            });
            ui.add_space(6.0);
        }

        ui.columns(2, |cols| {
            cols[0].strong("Baseline JSON Payload");
            cols[0].add(
                egui::TextEdit::multiline(&mut self.diff_baseline)
                    .hint_text("Baseline JSON")
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(5),
            );
            cols[1].strong("Candidate JSON Payload");
            cols[1].add(
                egui::TextEdit::multiline(&mut self.diff_candidate)
                    .hint_text("Candidate JSON")
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(5),
            );
        });

        ui.add_space(6.0);
        match diff_json_payloads(&self.diff_baseline, &self.diff_candidate) {
            Ok(rep) => {
                ui.group(|ui| {
                    ui.strong(format!(
                        "Structural Diff Summary: Breaking Changes = {} | Non-Breaking Additions/Edits = {}",
                        rep.breaking_count, rep.non_breaking_count
                    ));
                    for d in &rep.diffs {
                        let col = if d.breaking { red } else { amber };
                        ui.colored_label(
                            col,
                            format!(
                                "[{}] {} ({}) : {} -> {}",
                                if d.breaking { "BREAKING" } else { "NON-BREAKING" },
                                d.pointer,
                                d.change_kind,
                                d.baseline_value,
                                d.candidate_value
                            ),
                        );
                    }
                });
            }
            Err(e) => {
                ui.colored_label(red, e.to_string());
            }
        }
    }

    fn render_latency_lab(&mut self, ui: &mut egui::Ui) {
        let green = Color32::from_rgb(34, 197, 94);
        let cyan = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);

        ui.heading("4. Latency Percentile Histogram & Tail Fan-Out Lab");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.latency_sla_ms, 2.0..=50.0).text("SLA Target (ms)"));
        });
        ui.separator();

        let samples = self
            .engine
            .requests
            .iter()
            .find(|r| r.id == self.selected_request_id)
            .map(|r| r.sample_latencies_ms.clone())
            .unwrap_or_else(|| vec![4.2, 4.8, 5.1, 5.4, 6.2, 11.8]);

        if let Ok(rep) = analyze_latency(&samples, self.latency_sla_ms) {
            ui.horizontal_wrapped(|ui| {
                for (lbl, val) in [
                    ("p50 (Median)", format!("{:.2} ms", rep.p50_ms)),
                    ("p90", format!("{:.2} ms", rep.p90_ms)),
                    ("p95", format!("{:.2} ms", rep.p95_ms)),
                    ("p99 (Tail)", format!("{:.2} ms", rep.p99_ms)),
                    ("Jitter (p99-p50)", format!("{:.2} ms", rep.jitter_ms)),
                    ("SLA Pass Rate", format!("{:.1}%", rep.sla_pass_rate_pct)),
                ] {
                    ui.group(|ui| {
                        ui.small(lbl);
                        ui.strong(val);
                    });
                }
            });

            if self.subpage == 1 {
                ui.add_space(8.0);
                ui.group(|ui| {
                    ui.strong("Microservice Fan-Out Tail Amplification & Little's Law Concurrency");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(&mut self.fanout_services, 1..=64)
                                .text("Parallel Fan-Out Services"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.fanout_rps, 10.0..=2000.0)
                                .text("Arrival Rate (RPS)"),
                        );
                    });
                    let fan = calculate_tail_fanout(
                        self.fanout_services,
                        rep.p99_ms,
                        self.fanout_rps,
                        rep.mean_ms,
                    );
                    ui.monospace(format!(
                        "All {} services within single-service p99: {:.2}% probability | Amplified Aggregate p99: {:.2} ms | Little's Law In-Flight Concurrency (L = lambda * W): {:.2} requests",
                        fan.fanout_services,
                        fan.aggregate_all_within_p99_prob_pct,
                        fan.amplified_tail_p99_ms,
                        fan.littles_law_concurrency
                    ));
                });
                return;
            }

            // Draw visual latency bar waterfall
            ui.add_space(8.0);
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().max(520.0), 170.0),
                Sense::hover(),
            );
            let painter = ui.painter_at(rect);
            let bg = if self.dark_mode {
                Color32::from_rgb(9, 14, 28)
            } else {
                Color32::from_rgb(241, 245, 249)
            };
            painter.rect_filled(rect, 6.0, bg);

            let max_v = rep.max_ms.max(self.latency_sla_ms).max(1.0) as f32;
            let bar_w = ((rect.width() - 30.0) / (samples.len().max(1) as f32)).min(48.0);
            for (idx, &s) in samples.iter().enumerate() {
                let frac = ((s as f32) / max_v).clamp(0.05, 1.0);
                let bh = frac * (rect.height() - 36.0);
                let x0 = rect.left() + 16.0 + (idx as f32) * bar_w;
                let bar_rect = Rect::from_min_max(
                    Pos2::new(x0, rect.bottom() - 18.0 - bh),
                    Pos2::new(x0 + bar_w - 6.0, rect.bottom() - 18.0),
                );
                let col = if s <= self.latency_sla_ms {
                    green
                } else {
                    amber
                };
                painter.rect_filled(bar_rect, 3.0, col);
            }
            let sla_y = rect.bottom()
                - 18.0
                - ((self.latency_sla_ms as f32 / max_v).clamp(0.0, 1.0)) * (rect.height() - 36.0);
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 8.0, sla_y),
                    Pos2::new(rect.right() - 8.0, sla_y),
                ],
                Stroke::new(1.5, cyan),
            );
        }
    }

    fn render_code_forge(&mut self, ui: &mut egui::Ui) {
        ui.heading("5. Polyglot Client Code & OpenAPI 3.1.0 Spec Forge");
        if self.subpage == 1 {
            let spec = export_openapi_spec(&self.engine.requests, &self.engine.env_vars);
            let pretty = serde_json::to_string_pretty(&spec).unwrap_or_default();
            ui.add(
                egui::TextEdit::multiline(&mut pretty.as_str())
                    .hint_text("OpenAPI 3.1.0 Specification")
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(18),
            );
            return;
        }

        ui.horizontal(|ui| {
            for (lbl, target) in [
                ("Rust (reqwest)", "rust_reqwest"),
                ("cURL (Bash)", "curl"),
                ("Python (httpx)", "python_httpx"),
                ("TypeScript (fetch)", "ts_fetch"),
            ] {
                if ui
                    .selectable_label(self.codegen_target == target, lbl)
                    .clicked()
                {
                    self.codegen_target = target.into();
                }
            }
        });
        ui.separator();

        let code = self
            .engine
            .requests
            .iter()
            .find(|r| r.id == self.selected_request_id)
            .and_then(|req| {
                generate_client_code(req, &self.engine.env_vars, &self.codegen_target).ok()
            })
            .unwrap_or_else(|| "// Select a valid request".into());

        ui.add(
            egui::TextEdit::multiline(&mut code.as_str())
                .hint_text("Generated Client Code")
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(16),
        );
    }

    fn render_chat(&mut self, ui: &mut egui::Ui) {
        ui.heading("PacketCraft API & MCP Co-Designer Chat");
        ui.label("no model selected -- connect an MCP client or local Ollama endpoint to inspect API contracts.");
        ui.separator();
        for (who, msg) in &self.chat_history {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{who}:"));
                ui.label(msg);
            });
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.chat_input)
                    .hint_text("Ask about MCP frames, JSONPointer diffs, or p99 latency...")
                    .desired_width(420.0),
            );
            if ui.button("Send").clicked() && !self.chat_input.trim().is_empty() {
                let q = self.chat_input.trim().to_string();
                self.chat_input.clear();
                self.chat_history.push(("You".into(), q));
                self.chat_history.push((
                    "PacketCraft".into(),
                    "no model selected -- use the 14 PacketCraft MCP tools (`validate_mcp_frame`, `diff_json_payloads`, `analyze_latency`, `generate_client_code`) from your agent IDE.".into(),
                ));
            }
        });
    }

    fn render_help_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("PacketCraft Documentation & Reference (F1)");
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (HelpTab::GetStarted, "Get Started"),
                (HelpTab::ComposerEnv, "Composer & Env Vault"),
                (HelpTab::McpJsonRpc, "MCP & JSON-RPC"),
                (HelpTab::DiffContracts, "Diff & Latency"),
                (HelpTab::CliMcp, "CLI & MCP"),
                (HelpTab::TechnicalInfo, "Technical Info"),
            ] {
                if ui.selectable_label(self.help_tab == tab, label).clicked() {
                    self.help_tab = tab;
                }
            }
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            let _ = HELP_MD;
            crate::help_docs::render_help_tab_content(self, ui);
        });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if self.show_palette {
            let mut open = self.show_palette;
            let mut nav_target: Option<(Page, usize)> = None;
            egui::Window::new("Command Palette")
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.palette_query)
                            .hint_text("Filter commands..."),
                    );
                    for (label, page, sub) in [
                        ("Composer: Request Runner", Page::Composer, 0),
                        ("Composer: Collection & Env Vault", Page::Composer, 1),
                        ("MCP 2026-07-28 Frame Linter", Page::McpDissector, 0),
                        ("JSON-RPC Frame Builder", Page::McpDissector, 1),
                        ("Structural JSONPointer Diff", Page::JsonDiff, 0),
                        ("Contract Assertion Verifier", Page::JsonDiff, 1),
                        ("p50 / p95 / p99 Latency Histogram", Page::LatencyLab, 0),
                        ("Tail Fan-Out & Little's Law", Page::LatencyLab, 1),
                        ("Polyglot Client Code Forge", Page::CodeForge, 0),
                        ("OpenAPI 3.1.0 Spec Exporter", Page::CodeForge, 1),
                        ("Help Documentation (F1)", Page::Help, 0),
                    ] {
                        if (self.palette_query.is_empty()
                            || label
                                .to_ascii_lowercase()
                                .contains(&self.palette_query.to_ascii_lowercase()))
                            && ui.button(label).clicked()
                        {
                            nav_target = Some((page, sub));
                        }
                    }
                });
            self.show_palette = open;
            if let Some((page, sub)) = nav_target {
                self.goto(page, sub);
                self.show_palette = false;
            }
        }
        if self.show_shortcuts {
            egui::Window::new("Keyboard Shortcuts")
                .open(&mut self.show_shortcuts)
                .show(ctx, |ui| {
                    ui.label("F1: Open 6-Tab Help");
                    ui.label("Ctrl+K: Toggle Command Palette");
                    ui.label("Ctrl+MouseWheel: Zoom UI (0.75x .. 1.75x)");
                });
        }
        if self.show_licenses {
            egui::Window::new("Licenses & Attribution")
                .open(&mut self.show_licenses)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(ATTRIBUTION_MD);
                    });
                });
        }
        if self.show_about {
            egui::Window::new("About PacketCraft")
                .open(&mut self.show_about)
                .show(ctx, |ui| {
                    ui.heading(format!("PacketCraft v{APP_VERSION}"));
                    ui.label("Zero-Bloat Pure-Rust Local API & MCP Protocol Workbench.");
                });
        }
    }
}

impl eframe::App for PacketCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.handle_shortcuts(&ctx);

        egui::Panel::top("packetcraft_top_menu").show(ui, |ui| {
            self.render_menu_bar(&ctx, ui);
        });
        egui::Panel::bottom("packetcraft_status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_line);
            });
        });
        egui::Panel::left("packetcraft_sidebar")
            .default_size(225.0)
            .show(ui, |ui| {
                self.render_sidebar(ui);
            });
        egui::CentralPanel::default().show(ui, |ui| {
            self.render_page(ui);
        });

        self.render_modals(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    fn temp_app() -> PacketCraftApp {
        let mut p = std::env::temp_dir();
        p.push(format!("packetcraft_app_test_{}.db", std::process::id()));
        PacketCraftApp::with_db_path(p)
    }

    #[test]
    fn subapp_registry_exposes_all_six_workbenches() {
        let reg = subapps::registry();
        assert_eq!(reg.len(), 6);
        let total_subpages: usize = reg.iter().map(|w| w.subpages().len()).sum();
        assert_eq!(total_subpages, 12);
    }

    #[test]
    fn headless_egui_kittest_renders_all_twelve_workbench_subpages() {
        let mut app = temp_app();
        for wb in subapps::registry() {
            for sp in wb.subpages() {
                app.goto(sp.page, sp.sub);
                let mut harness = Harness::new_ui(|ui| {
                    let ctx = ui.ctx().clone();
                    app.render_menu_bar(&ctx, ui);
                    app.render_sidebar(ui);
                    app.render_page(ui);
                });
                harness.run();
            }
        }
        let _ = std::fs::remove_file(&app.db_path);
    }

    #[test]
    fn headless_egui_kittest_renders_all_six_help_tabs_and_both_themes() {
        let mut app = temp_app();
        app.goto(Page::Help, 0);
        for tab in [
            HelpTab::GetStarted,
            HelpTab::ComposerEnv,
            HelpTab::McpJsonRpc,
            HelpTab::DiffContracts,
            HelpTab::CliMcp,
            HelpTab::TechnicalInfo,
        ] {
            app.help_tab = tab;
            app.dark_mode = !app.dark_mode;
            let mut harness = Harness::new_ui(|ui| {
                let ctx = ui.ctx().clone();
                app.apply_theme(&ctx);
                app.render_page(ui);
            });
            harness.run();
        }
        let _ = std::fs::remove_file(&app.db_path);
    }
}
