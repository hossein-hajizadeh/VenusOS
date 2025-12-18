use crate::{
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
    tests, trace_info, trace_warn,
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Runtime integration tests entry point.
pub struct UserTestCommand;

impl CommandHandler for UserTestCommand {
    fn name(&self) -> &'static str {
        "utest"
    }

    fn description(&self) -> &'static str {
        "Runtime test runner: fs [case|list]"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        tests::ensure_registry_ready();

        if args.is_empty() || matches!(args[0], "help" | "list") {
            self.print_help(console);
            return Ok(());
        }

        if args[0] == "all" {
            self.run_all_suites();
            return Ok(());
        }

        let suite_name = args[0];
        let suite = match tests::registry::get_suite(suite_name) {
            Some(entry) => entry,
            None => {
                console.write_line(&format!(
                    "Unknown test suite: {} (use 'utest list' to inspect)",
                    suite_name
                ));
                return Ok(());
            }
        };

        if matches!(args.get(1).copied(), Some("list") | Some("help")) {
            (suite.list)(console);
            return Ok(());
        }

        let selection = args.get(1).copied();
        let success = (suite.run)(selection);
        if success {
            trace_info!("[UTEST] {} suite completed successfully", suite.name);
        } else {
            trace_warn!("[UTEST] {} suite reported failures", suite.name);
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        let mut suites: Vec<String> = Vec::new();
        suites.push("utest all".to_string());
        tests::ensure_registry_ready();

        tests::registry::for_each_suite(|suite| {
            suites.push(format!("utest {}", suite.name));
        });

        let suite_refs: Vec<&str> = suites.iter().map(|s| s.as_str()).collect();
        complete_phrases(line, &suite_refs)
    }
}

impl UserTestCommand {
    fn print_help(&self, console: &ConsoleClient) {
        console.write_line("Available runtime tests:");
        console.write_line("  utest all        - run every registered suite");
        tests::registry::for_each_suite(|suite| {
            console.write_line(&format!(
                "  utest {:<10} - {}",
                suite.name, suite.description
            ));
        });
        console.write_line("Use 'utest <suite> list' to inspect suite-specific cases.");
    }

    fn run_all_suites(&self) {
        let mut all_passed = true;
        tests::registry::for_each_suite(|suite| {
            let success = (suite.run)(None);
            if success {
                trace_info!("[UTEST] {} suite completed successfully", suite.name);
            } else {
                trace_warn!("[UTEST] {} suite reported failures", suite.name);
                all_passed = false;
            }
        });

        if all_passed {
            trace_info!("[UTEST] all suites completed successfully");
        } else {
            trace_warn!("[UTEST] some suites reported failures");
        }
    }
}
