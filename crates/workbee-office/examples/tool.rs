//! Chạy một công cụ mở rộng (`workbee_office::tools`) từ dòng lệnh: `tool <tên> '<json tham số>'`.

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(name) = args.next() else {
        eprintln!("cách dùng: tool <tên> '<json>'");
        std::process::exit(2);
    };
    let raw = args.next().unwrap_or_else(|| "{}".into());
    let value: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(error) => {
            eprintln!("JSON không hợp lệ: {error}");
            std::process::exit(2);
        }
    };
    let mut progress = |_: usize, _: usize| {};
    let cancelled = || false;
    let mut ctx = workbee_office::tools::ToolContext {
        log: None,
        item: None,
        progress: &mut progress,
        cancelled: &cancelled,
    };
    match workbee_office::tools::run_tool(&name, value, &mut ctx) {
        Ok(out) => println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default()),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
