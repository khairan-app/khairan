//! `khairan-llm`: Sténo's local language model helper. It writes a meeting summary (or any
//! text the core asks for) with a GGUF model through llama.cpp, entirely offline: no network
//! access, no tool, prompt in, text out. The core starts it as a separate process
//! (`agents/local.rs`), so a crash or an out-of-memory error never takes the app down.
//!
//! ```text
//! khairan-llm generate --model <file.gguf> --job <job.json|->   answer on stdout, events on stderr
//! khairan-llm info [--model <file.gguf>]                      JSON: GPU offload, threads, model
//! khairan-llm --version
//! ```
//!
//! Exit codes: 0 done, 3 the request does not fit in the context window, 4 a rewrite reached its
//! length limit before its end (never printed cut), 1 any other failure.

mod engine;
mod job;

use anyhow::{Context, Result};
use std::path::PathBuf;

fn usage() -> &'static str {
    "usage: khairan-llm generate --model <file.gguf> --job <job.json> | khairan-llm info [--model <file.gguf>] | khairan-llm --version"
}

/// Value following `flag` in `args`.
fn flag(args: &[String], name: &str) -> Option<PathBuf> {
    args.windows(2).find(|w| w[0] == name).map(|w| PathBuf::from(&w[1]))
}

fn run(args: &[String]) -> Result<i32> {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("khairan-llm {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        Some("generate") => {
            let model = flag(args, "--model").context(usage())?;
            let job_file = flag(args, "--job").context(usage())?;
            // `-`: the job comes on stdin (the core's way: no file holds the request).
            let text = if job_file.as_os_str() == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).context("cannot read the job on stdin")?;
                s
            } else {
                std::fs::read_to_string(&job_file).with_context(|| format!("cannot read {}", job_file.display()))?
            };
            let job: job::Job = serde_json::from_str(&text).context("invalid job file")?;
            match engine::generate(&model, &job) {
                Ok(answer) => {
                    println!("{answer}");
                    Ok(0)
                }
                Err(e) => match told_apart(&e) {
                    Some((code, exit)) => {
                        job::Event::Error { code, message: e.to_string() }.emit();
                        Ok(exit)
                    }
                    None => Err(e),
                },
            }
        }
        Some("info") => {
            let model = flag(args, "--model");
            println!("{}", engine::info(model.as_deref())?);
            Ok(0)
        }
        _ => {
            eprintln!("{}", usage());
            Ok(2)
        }
    }
}

/// The failures the core tells apart: their event code and exit code.
fn told_apart(e: &anyhow::Error) -> Option<(&'static str, i32)> {
    if e.downcast_ref::<engine::ContextOverflow>().is_some() {
        Some(("context_overflow", job::EXIT_CONTEXT_OVERFLOW))
    } else if e.downcast_ref::<engine::LengthLimit>().is_some() {
        Some(("length_limit", job::EXIT_LENGTH_LIMIT))
    } else {
        None
    }
}

/// Linux: when memory runs out, the kernel kills this process before the app or the audio sidecar
/// (raising one's own score needs no privilege).
fn prefer_oom_kill() {
    #[cfg(target_os = "linux")]
    let _ = std::fs::write("/proc/self/oom_score_adj", "500");
}

fn main() {
    prefer_oom_kill();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(code) => code,
        Err(e) => {
            job::Event::Error { code: "failed", message: format!("{e:#}") }.emit();
            1
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The core reads the exit code: a context overflow and a rewrite cut at its limit are told
    /// apart from any other failure (`agents/local.rs`, `answer_of`).
    #[test]
    fn overflow_and_length_limit_have_their_own_exit_codes() {
        let overflow = anyhow::Error::from(engine::ContextOverflow { tokens: 9_000, n_ctx: 8_192 });
        assert_eq!(told_apart(&overflow), Some(("context_overflow", 3)));
        let cut = anyhow::Error::from(engine::LengthLimit { max_tokens: 4_096 }).context("rewrite");
        assert_eq!(told_apart(&cut), Some(("length_limit", 4)));
        assert_eq!(told_apart(&anyhow::anyhow!("decode: failed")), None);
    }
}
