//! Standalone build of the same offline TUI, without the CLI or its network stack.
#[path = "../../src/tui/mod.rs"]
mod tui;

fn main() -> anyhow::Result<()> {
    tui::run()
}
