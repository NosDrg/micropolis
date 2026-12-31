use std::io::Write;
use std::process::{Command, Stdio};

use sim_api::CitySummary;

#[test]
fn cli_stdin_ndjson_milestones_and_save_load_roundtrip() {
    let bin = env!("CARGO_BIN_EXE_sim-cli");
    let save_path = std::env::temp_dir().join("sim_cli_test_save.json");
    let _ = std::fs::remove_file(&save_path);

    let ndjson = concat!(
        r#"{"Build": {"x": 0, "y": 0, "w": 12, "h": 12, "floors": 1, "kind": "PowerPlant"}}"#,
        "\n",
        r#"{"Build": {"x": 12, "y": 0, "w": 6, "h": 6, "floors": 2, "kind": "ZoneR"}}"#,
        "\n",
        r#"{"Step": {"ticks": 50}}"#,
        "\n"
    );

    let mut child = Command::new(bin)
        .args([
            "--width",
            "32",
            "--height",
            "32",
            "--seed",
            "42",
            "--every",
            "25",
            "--save",
            save_path.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sim-cli");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(ndjson.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "sim-cli failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).unwrap();
    let summaries: Vec<CitySummary> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid CitySummary JSON"))
        .collect();
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].tick, 25);
    assert_eq!(summaries[1].tick, 50);

    // Reload saved session and step 10 more ticks
    let mut child2 = Command::new(bin)
        .args(["--load", save_path.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sim-cli --load");

    child2
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"{\"Step\": {\"ticks\": 10}}\n")
        .unwrap();
    let out2 = child2.wait_with_output().unwrap();
    assert!(
        out2.status.success(),
        "sim-cli --load failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );

    let stdout2 = String::from_utf8(out2.stdout).unwrap();
    let final_summary: CitySummary =
        serde_json::from_str(stdout2.trim()).expect("valid CitySummary JSON");
    assert_eq!(final_summary.tick, 60);

    let _ = std::fs::remove_file(&save_path);
}
