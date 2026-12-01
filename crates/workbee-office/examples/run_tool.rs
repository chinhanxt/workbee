//! Chạy một công cụ mở rộng từ dòng lệnh, đúng JSON giao diện gửi: `run_tool <tên> '<json args>'`.
//! Kết quả JSON in ra stdout; dùng để kiểm thử đầu-cuối.

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), Some(json)) = (args.next(), args.next()) else {
        eprintln!("cách dùng: run_tool <tên công cụ> '<json tham số>'");
        std::process::exit(2);
    };
    let value: serde_json::Value = match serde_json::from_str(&json) {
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
