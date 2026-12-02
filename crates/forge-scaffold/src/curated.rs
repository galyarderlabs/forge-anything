//! The project structure the scaffold seeds: the 17 departments, their
//! audit templates, and the decision-log template. Skills, agents, and
//! commands are no longer curated here: the scaffold ships none of them.
//! They live in `.agents/` (repo scope, user scope `~/.agents`, the copy
//! built into the binary) and the MCP reads them in that order.

/// The 17 departments, in the order the shell scaffold used.
pub const DEPARTMENTS: &[&str] = &[
    "Executive",
    "Product",
    "Engineering",
    "Creative",
    "Growth",
    "Security",
    "Infrastructure",
    "Finance",
    "Legal",
    "Knowledge",
    "Operations",
    "Customer Success",
    "People",
    "Data",
    "Trading",
    "External Relations",
    "Life",
];

/// Which audit template seeds each department, from `<source>/docs/templates/`.
/// Mirrors the shell scaffold's name-pattern mapping, made explicit.
pub fn audit_template_for(department: &str) -> Option<&'static str> {
    match department {
        "Executive" => Some("Forge-Anything Executive Audit.md"),
        "Product" => Some("Forge-Anything Product Audit.md"),
        "Engineering" => Some("Forge-Anything Engineering Audit.md"),
        "Creative" => Some("Forge-Anything Creative Audit.md"),
        "Growth" => Some("Forge-Anything Growth Audit.md"),
        "Security" => Some("Forge-Anything Security Audit.md"),
        "Infrastructure" => Some("Forge-Anything Infrastructure Audit.md"),
        "Finance" => Some("Forge-Anything Finance Audit.md"),
        "Legal" => Some("Forge-Anything Legal Audit.md"),
        "Knowledge" => Some("Forge-Anything Knowledge Audit.md"),
        "Operations" => Some("Forge-Anything Operations Audit.md"),
        "Customer Success" => Some("Forge-Anything Customer Success Audit.md"),
        "People" => Some("Forge-Anything People Audit.md"),
        "Data" => Some("Forge-Anything Data Audit.md"),
        "Trading" => Some("Forge-Anything Trading Audit.md"),
        "External Relations" => Some("Forge-Anything External Relations Audit.md"),
        "Life" => Some("Forge-Anything Life Audit.md"),
        _ => None,
    }
}

/// Report template seeded into `docs/reports/`.
pub const DECISION_LOG_TEMPLATE: &str = "Forge-Anything Decision Log Template.md";
