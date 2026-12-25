use serde::Serialize;

/// 화면은 `code`로 분기하고 `message`를 사용자에게 보여준다.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        // 32: 다른 프로세스가 파일을 쓰는 중 (ERROR_SHARING_VIOLATION)
        if cfg!(windows) && e.raw_os_error() == Some(32) {
            return Self::new("in_use", "다른 프로그램이 파일을 쓰고 있습니다. TF2나 탐색기 창을 닫고 다시 시도하세요.");
        }
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Self::new(
                "permission_denied",
                "Team Fortress 2 폴더에 쓸 수 없습니다. 관리자 권한이 필요하거나 파일이 사용 중입니다.",
            ),
            _ => Self::new("io", format!("파일 작업에 실패했습니다: {e}")),
        }
    }
}
