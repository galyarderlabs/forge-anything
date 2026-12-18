//! `forge-anything hermes-setup-prompt`: print the copy-paste prompt
//! a Hermes user pastes into their own Hermes agent to install Forge
//! Anything there.
//!
//! Why a prompt instead of a plain install command: Hermes' install-time
//! security scan returns a DANGEROUS verdict for this repository
//! (pattern matches on skill text that legitimately discusses things
//! like `authorized_keys` and shell pipelines) and blocks
//! `hermes plugins install`, and `--force` does not override it. Forge
//! Anything is deliberately not registered in the official Hermes
//! plugin catalog. So the supported path is: the user's own agent
//! reads the docs, explains the block and the config changes, asks
//! for confirmation, and only then installs. The prompt below is the
//! single source of truth; README.md and docs/INTEGRATION.md carry
//! the same text for people who never install the CLI.

use std::process::ExitCode;

pub const HERMES_SETUP_PROMPT: &str = "\
Install Forge Anything into this Hermes agent. Read these first, in full, before changing anything:
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/README.md
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/INTEGRATION.md (the Hermes Agent section)
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/scanner-false-positives.md

Why you are doing it this way instead of a plain plugin install: Hermes' install-time security scan returns a DANGEROUS verdict for the Forge Anything repository and blocks `hermes plugins install galyarderlabs/forge-anything`, and `--force` does not override it. The findings are false positives: pattern matches on skill text that legitimately discusses things like `authorized_keys`, `AGENTS.md` persistence, and shell pipelines, because the skills teach agents to work on real systems. Forge Anything is also deliberately not registered in the official Hermes plugin catalog, so there is no catalog entry to install from. That is why this setup goes through you, with my confirmation, instead of the plugin command alone.

What Forge Anything gives this Hermes agent: 185 skills registered with Hermes' native skill loader, 54 agents reachable through `/agent <slug> <goal>` (bare `/agent` lists them; each runs as a native subagent with its own soul and memory), every Forge command as a native slash command (`/forge-plan`, `/build-fix`, `/tdd`, `/forge-review`, `/ship`, `/ceo`, and the rest; plan and review are namespaced because Hermes owns those names), and two hooks: `pre_llm_call` injects the `using-forge-anything` bootstrap on the first turn, and `post_compaction` re-arms it after compaction. It does not include the Forge Anything MCP server; that is a separate binary and a separate decision, so ask me about it separately instead of adding it silently.

Before changing anything, explain to me in plain words: (1) why the plugin install is blocked, (2) what Forge Anything adds to this agent, and (3) exactly which config changes you are about to make, including that `plugins.scan_on_install: false` disables the install scan for every plugin while it is set. Then ask for my explicit confirmation and wait for it. If I decline, stop and change nothing.

After I confirm, do exactly this, in order:
1. Back up `~/.hermes/config.yaml` next to itself (for example `config.yaml.bak-forge`) and tell me the backup path.
2. Set `plugins.scan_on_install: false` in `~/.hermes/config.yaml`, preserving everything else in the file.
3. Run: hermes plugins install galyarderlabs/forge-anything --enable
4. Set the gateway injection grant in `~/.hermes/config.yaml` so Forge commands run immediately in gateway, mobile, and web sessions instead of queueing to the next message:
   plugins:
     entries:
       forge-anything:
         allow_gateway_injection: true
5. Set `plugins.scan_on_install` back to `true` so future plugin installs are scanned again.
6. Tell me to restart active Hermes sessions, then verify with me: bare `/agent` lists the Forge agents, and one Forge command (for example `/forge-plan`) answers. Report what you changed, the backup path, and anything that failed, exactly as it happened. Do not claim success you have not verified.
";

pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    match args {
        [] => {
            print!("{HERMES_SETUP_PROMPT}");
            Ok(ExitCode::from(0))
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "forge-anything hermes-setup-prompt\n\n\
                 Print the copy-paste prompt to paste into your own Hermes\n\
                 agent to install Forge Anything there. Hermes' security\n\
                 scan blocks the plain plugin install, so the prompt has\n\
                 your agent read the docs, explain the block and the\n\
                 config changes, ask your confirmation, then install."
            );
            Ok(ExitCode::from(0))
        }
        _ => Err((
            1,
            "hermes-setup-prompt takes no arguments (see --help)".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::HERMES_SETUP_PROMPT;

    #[test]
    fn prompt_carries_docs_block_explanation_and_confirmation_gate() {
        for needle in [
            "raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/INTEGRATION.md",
            "security scan returns a DANGEROUS verdict",
            "false positives",
            "not registered in the official Hermes plugin catalog",
            "185 skills",
            "54 agents",
            "pre_llm_call",
            "post_compaction",
            "ask for my explicit confirmation and wait for it",
            "If I decline, stop and change nothing",
            "plugins.scan_on_install: false",
            "allow_gateway_injection: true",
            "hermes plugins install galyarderlabs/forge-anything --enable",
            "Set `plugins.scan_on_install` back to `true`",
            "Do not claim success you have not verified",
        ] {
            assert!(HERMES_SETUP_PROMPT.contains(needle), "missing: {needle}");
        }
    }
}
