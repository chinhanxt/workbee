//! Lớp dùng chung của CLI `workbee`: quản lý tích hợp hệ điều hành và định dạng báo cáo.
//! Không phụ thuộc workbee-gui, Tauri, GTK hay WebKit để lệnh CLI chạy trên máy không có giao diện.

pub mod integration;
pub mod output;
pub mod self_uninstall;
pub mod uri;
