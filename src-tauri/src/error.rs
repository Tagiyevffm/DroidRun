use std::fmt::Display;

pub type AppResult<T> = anyhow::Result<T>;

pub fn format_error(err: impl Display) -> String {
    format!("{err:#}")
}

#[macro_export]
macro_rules! ctx {
    ($expr:expr, $($arg:tt)+) => {
        $expr.with_context(|| format!($($arg)+))
    };
}
