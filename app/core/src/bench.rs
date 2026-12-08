//! `lsfg-vk-cli benchmark`: how many frames per second lsfg-vk itself can process on a GPU, without a game.

use anyhow::{Context, Result, bail};
use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub gpu: Option<String>,
    pub width: u32,
    pub height: u32,
    pub multiplier: u32,
    pub flow_scale: f32,
    pub performance_mode: bool,
    pub seconds: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Result_ {
    pub run: Run,
    /// Real frames per second lsfg-vk can take in at these settings (the game's frame rate can't usefully go above this).
    pub base_fps: f64,
    /// Frames per second it puts out (base × multiplier).
    pub output_fps: f64,
}

/// Pull `Base FPS : 486.99 fps` style values out of the CLI's report.
fn field(text: &str, name: &str) -> Option<f64> {
    let line = text.lines().find(|l| l.trim_start().starts_with(name))?;
    let v = line.split(':').nth(1)?.split_whitespace().next()?;
    v.parse().ok()
}

pub fn parse(run: Run, text: &str) -> Result<Result_> {
    match (field(text, "Base FPS"), field(text, "Output FPS")) {
        (Some(base_fps), Some(output_fps)) => Ok(Result_ { run, base_fps, output_fps }),
        _ => {
            let err: Vec<&str> =
                text.lines().filter(|l| !l.starts_with("Warning: Unable to set real-time") && !l.trim().is_empty()).collect();
            bail!("lsfg-vk-cli benchmark failed: {}", err.join(" "))
        }
    }
}

/// Run one benchmark (blocks for `seconds` plus start-up; call it off the UI thread).
pub fn run(r: Run) -> Result<Result_> {
    let mut c = Command::new("lsfg-vk-cli");
    c.arg("benchmark")
        .args(["-w", &r.width.to_string(), "-h", &r.height.to_string()])
        .args(["-m", &r.multiplier.max(2).to_string(), "-f", &format!("{:.2}", r.flow_scale)])
        .args(["-t", &r.seconds.max(1).to_string()]);
    if r.performance_mode {
        c.arg("-p");
    }
    if let Some(g) = &r.gpu {
        c.args(["-g", g]);
    }
    let out = c.output().context("running lsfg-vk-cli (is lsfg-vk installed?)")?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    parse(r, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_report() {
        let text = "Warning: Unable to set real-time scheduling.\n..Benchmark results for lsfg-vk\nIterations           : 36\n\
                    Base FPS             : 486.99 fps\nOutput FPS           : 973.97 fps\n";
        let run = Run { gpu: None, width: 1920, height: 1080, multiplier: 2, flow_scale: 0.75, performance_mode: false, seconds: 3 };
        let r = parse(run.clone(), text).unwrap();
        assert_eq!((r.base_fps, r.output_fps), (486.99, 973.97));
        assert!(parse(run, "An error occured during the benchmark:\n- boom\n").unwrap_err().to_string().contains("boom"));
    }
}
