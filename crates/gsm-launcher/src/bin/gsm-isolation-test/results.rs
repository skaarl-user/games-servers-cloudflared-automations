use std::process::ExitCode;

/// The results of all tests.
#[derive(Debug, Default)]
pub(crate) struct Results {
    passed: usize,
    failed: Vec<String>,
}

impl Results {
    /// Shows and keeps the result of one test.
    pub(crate) fn add(&mut self, name: &str, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.passed += 1;
                println!("PASS  {name}");
            }
            Err(cause) => {
                println!("FAIL  {name}: {cause}");
                self.failed.push(name.to_owned());
            }
        }
    }

    /// Shows the title of a group of tests.
    pub(crate) fn title(title: &str) {
        println!("\n== {title} ==");
    }

    /// Shows a fact that is not a result.
    pub(crate) fn note(text: &str) {
        println!("NOTE  {text}");
    }

    /// Shows the summary.
    pub(crate) fn finish(self) -> ExitCode {
        println!("\n{} tests passed.", self.passed);
        if self.failed.is_empty() {
            println!("The isolation operates correctly on this computer.");
            ExitCode::SUCCESS
        } else {
            println!("{} tests failed:", self.failed.len());
            for name in &self.failed {
                println!("  {name}");
            }
            ExitCode::FAILURE
        }
    }
}
