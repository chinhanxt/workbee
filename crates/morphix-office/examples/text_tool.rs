//! Chạy công cụ chữ tiếng Việt từ dòng lệnh: `text_tool '<json TextTool>'` (chữ đọc từ stdin).

use std::io::Read;

fn main() {
    let Some(tool) = std::env::args().nth(1) else {
        eprintln!("cách dùng: echo 'chữ' | text_tool '<json TextTool>'");
        std::process::exit(2);
    };
    let tool: morphix_office::vn::TextTool = match serde_json::from_str(&tool) {
        Ok(tool) => tool,
        Err(error) => {
            eprintln!("JSON không hợp lệ: {error}");
            std::process::exit(2);
        }
    };
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("không đọc được stdin: {error}");
        std::process::exit(1);
    }
    match morphix_office::vn::run_text_tool(&tool, &input) {
        Ok(out) => println!("{out}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
