//! Chạy thử một việc AI từ dòng lệnh: `cargo run -p workbee-ai --example ai_tool -- <tên> '<json>'`.
use std::io::Write;

fn main() {
    let mut args = std::env::args().skip(1);
    let name = args.next().expect("tên việc");
    let value: serde_json::Value = serde_json::from_str(&args.next().unwrap_or_else(|| "{}".into())).expect("JSON");
    let mut progress = |done: usize, total: usize| eprint!("\r[{done}/{total}]   ");
    let cancelled = || false;
    let mut log = |line: &str| eprintln!("\n· {line}");
    let mut item = |r: &workbee_office::task::FileReport| eprintln!("\n= {} → {:?} ({})", r.input.display(), r.output, r.message);
    let mut ctx = workbee_office::tools::ToolContext { progress: &mut progress, cancelled: &cancelled, item: Some(&mut item), log: Some(&mut log) };
    let started = std::time::Instant::now();
    let mut token = |t: &str| {
        print!("{t}");
        let _ = std::io::stdout().flush();
    };
    let result = workbee_ai::run_tool(&name, value, &mut ctx, &mut token);
    workbee_ai::shutdown();
    eprintln!("\n--- {:.1}s", started.elapsed().as_secs_f64());
    match result {
        Ok(v) => eprintln!("{}", serde_json::to_string_pretty(&v).unwrap()),
        Err(e) => {
            eprintln!("LỖI: {e}");
            std::process::exit(1);
        }
    }
}
