//! Chạy một việc văn phòng từ dòng lệnh, đúng JSON giao diện gửi: `run_task '<json task>' file...`.
//! Dùng để kiểm thử đầu-cuối và chạy tay khi phát triển.

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(task) = args.next() else {
        eprintln!("cách dùng: run_task '<json OfficeTask>' <file|thư mục>...");
        std::process::exit(2);
    };
    let task: morphix_office::OfficeTask = match serde_json::from_str(&task) {
        Ok(task) => task,
        Err(error) => {
            eprintln!("JSON không hợp lệ: {error}");
            std::process::exit(2);
        }
    };
    let request = morphix_office::OfficeRequest {
        task,
        targets: args.map(Into::into).collect(),
        output: morphix_office::OutputMode::NewFile,
    };
    match morphix_office::run(&request, &mut |_, _| {}, &|| false) {
        Ok(reports) => {
            println!("{}", serde_json::to_string(&reports).unwrap_or_default());
            if reports.iter().any(|r| !r.ok) {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
