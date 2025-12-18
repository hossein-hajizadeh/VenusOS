use crate::{
    runtime_testing,
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
    trace_info, trace_warn,
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Runtime integration tests entry point.
pub struct RuntimeTestingCommand;

impl CommandHandler for RuntimeTestingCommand {
    fn name(&self) -> &'static str {
        "utest"
    }

    fn description(&self) -> &'static str {
        "Runtime test runner: fs [case|list]"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        runtime_testing::ensure_registry_ready();

        if args.is_empty() || matches!(args[0], "help" | "list") {
            self.print_help(console);
            return Ok(());
        }

        if args[0] == "all" {
            self.run_all_suites();
            return Ok(());
        }

        let suite_name = args[0];
        let suite = match runtime_testing::registry::get_suite(suite_name) {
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
            suite.list_cases(console);
            return Ok(());
        }

        let selection_case_name = args.get(1).copied();
        let success = suite.run_cases(selection_case_name);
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
        runtime_testing::ensure_registry_ready();

        runtime_testing::registry::for_each_suite(|suite| {
            suites.push(format!("utest {}", suite.name));
            suites.push(format!("utest {} list", suite.name));
            for case in suite.cases {
                suites.push(format!("utest {} {}", suite.name, case.name));
            }
        });

        let suite_refs: Vec<&str> = suites.iter().map(|s| s.as_str()).collect();
        complete_phrases(line, &suite_refs).map(|mut completion| {
            if !completion.ends_with(' ') {
                completion.push(' ');
            }
            completion
        })
    }
}

impl RuntimeTestingCommand {
    fn print_help(&self, console: &ConsoleClient) {
        console.write_line("Available runtime tests:");
        console.write_line("  utest all        - run every registered suite");
        runtime_testing::registry::for_each_suite(|suite| {
            console.write_line(&format!(
                "  utest {:<10} - {}",
                suite.name, suite.description
            ));
        });
        console.write_line("Use 'utest <suite> list' to inspect suite-specific cases.");
    }

    fn run_all_suites(&self) {
        let mut all_passed = true;
        runtime_testing::registry::for_each_suite(|suite| {
            let success = suite.run_cases(None);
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
