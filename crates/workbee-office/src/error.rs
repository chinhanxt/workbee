use std::path::PathBuf;

/// Lỗi của các tiện ích văn phòng. Thông điệp viết cho người dùng cuối (tiếng Việt).
#[derive(Debug, thiserror::Error)]
pub enum OfficeError {
    #[error("Không đọc/ghi được {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("File {0} không phải tài liệu Office hợp lệ (DOCX/XLSX hỏng hoặc bị mã hoá).")]
    NotOoxml(PathBuf),
    #[error("Thiếu phần {part} trong file.")]
    MissingPart { part: String },
    #[error("Tệp bị hỏng ở phần {part}: {message}")]
    Xml { part: String, message: String },
    #[error("{0}")]
    Invalid(String),
    #[error("Tính năng này chỉ có trên {0}.")]
    Unsupported(&'static str),
}

pub type Result<T> = std::result::Result<T, OfficeError>;

impl OfficeError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        OfficeError::Io {
            path: path.into(),
            source,
        }
    }
}
