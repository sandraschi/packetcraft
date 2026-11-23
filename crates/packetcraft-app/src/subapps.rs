//! Hierarchical `SubApp` sidebar registry for PacketCraft's 6 workbenches.

use crate::app::{AppLocale, Page};

#[derive(Debug, Clone, Copy)]
pub struct SubPage {
    pub page: Page,
    pub sub: usize,
    pub en: &'static str,
    pub de: &'static str,
}

impl SubPage {
    pub fn label(&self, locale: AppLocale) -> &'static str {
        match locale {
            AppLocale::En => self.en,
            AppLocale::De => self.de,
        }
    }
}

pub trait SubApp: Sync {
    fn id(&self) -> &'static str;
    fn title(&self, locale: AppLocale) -> &'static str;
    fn subpages(&self) -> &'static [SubPage];
}

struct CraftWorkbench {
    id: &'static str,
    en: &'static str,
    de: &'static str,
    subpages: &'static [SubPage],
}

impl SubApp for CraftWorkbench {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self, locale: AppLocale) -> &'static str {
        match locale {
            AppLocale::En => self.en,
            AppLocale::De => self.de,
        }
    }

    fn subpages(&self) -> &'static [SubPage] {
        self.subpages
    }
}

const COMPOSER_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::Composer,
        sub: 0,
        en: "Request Runner & Inspector",
        de: "Request-Runner & Inspektor",
    },
    SubPage {
        page: Page::Composer,
        sub: 1,
        en: "Collection & Env Vault",
        de: "Sammlung & Umgebungsvariablen",
    },
];

const MCP_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::McpDissector,
        sub: 0,
        en: "MCP 2026-07-28 Frame Linter",
        de: "MCP 2026-07-28 Frame-Pruefer",
    },
    SubPage {
        page: Page::McpDissector,
        sub: 1,
        en: "JSON-RPC Frame Builder",
        de: "JSON-RPC Frame-Generator",
    },
];

const DIFF_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::JsonDiff,
        sub: 0,
        en: "Structural JSONPointer Diff",
        de: "Struktureller JSON-Diff",
    },
    SubPage {
        page: Page::JsonDiff,
        sub: 1,
        en: "Contract Assertion Verifier",
        de: "Vertrags-Assertions-Pruefer",
    },
];

const LATENCY_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::LatencyLab,
        sub: 0,
        en: "p50 / p95 / p99 Histogram",
        de: "p50 / p95 / p99 Histogramm",
    },
    SubPage {
        page: Page::LatencyLab,
        sub: 1,
        en: "Tail Fan-Out & Little's Law",
        de: "Fan-Out & Little's Law",
    },
];

const CODEGEN_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::CodeForge,
        sub: 0,
        en: "cURL / Rust / Python / TS",
        de: "cURL / Rust / Python / TS",
    },
    SubPage {
        page: Page::CodeForge,
        sub: 1,
        en: "OpenAPI 3.1.0 Spec Export",
        de: "OpenAPI 3.1.0 Spezifikation",
    },
];

const ASSISTANT_SUBS: &[SubPage] = &[
    SubPage {
        page: Page::Chat,
        sub: 0,
        en: "Chat",
        de: "Chat",
    },
    SubPage {
        page: Page::Help,
        sub: 0,
        en: "Help (F1)",
        de: "Hilfe (F1)",
    },
];

static WORKBENCHES: [CraftWorkbench; 6] = [
    CraftWorkbench {
        id: "composer",
        en: "1. Composer & Collections",
        de: "1. Request-Composer",
        subpages: COMPOSER_SUBS,
    },
    CraftWorkbench {
        id: "mcp_dissector",
        en: "2. MCP & JSON-RPC Dissector",
        de: "2. MCP & JSON-RPC Prüfer",
        subpages: MCP_SUBS,
    },
    CraftWorkbench {
        id: "json_diff",
        en: "3. JSON Diff & Contracts",
        de: "3. JSON-Diff & Verträge",
        subpages: DIFF_SUBS,
    },
    CraftWorkbench {
        id: "latency_lab",
        en: "4. Latency & Percentile Lab",
        de: "4. Latenz & Perzentile",
        subpages: LATENCY_SUBS,
    },
    CraftWorkbench {
        id: "code_forge",
        en: "5. Polyglot Code & OpenAPI",
        de: "5. Code- & OpenAPI-Schmiede",
        subpages: CODEGEN_SUBS,
    },
    CraftWorkbench {
        id: "assistant",
        en: "6. Assistant & Help",
        de: "6. Assistent & Hilfe",
        subpages: ASSISTANT_SUBS,
    },
];

pub fn registry() -> Vec<&'static dyn SubApp> {
    WORKBENCHES.iter().map(|w| w as &dyn SubApp).collect()
}
