//! Chạy một công cụ mở rộng từ dòng lệnh: `admin_tool <tên> '<json tham số>'`, in kết quả JSON.

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), json) = (args.next(), args.next().unwrap_or_else(|| "{}".into())) else {
        eprintln!("cách dùng: admin_tool <tên công cụ> '<json>'");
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
