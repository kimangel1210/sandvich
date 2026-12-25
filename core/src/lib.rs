//! SANDVICH의 핵심 로직. 화면(Tauri)과 무관하게 테스트할 수 있다.
pub mod archive;
pub mod assets;
pub mod catalog;
pub mod crosshair;
pub mod custom;
pub mod edit;
pub mod error;
pub mod kv;
pub mod play;
pub mod steam;
pub mod update;

pub use error::{Error, Result};
