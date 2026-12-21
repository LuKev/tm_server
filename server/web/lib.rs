mod actions;
mod history;
mod play;
pub mod table;

pub type Result<T> = std::result::Result<T, &'static str>;

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
