//! Environment variables, read under the app's current name first (`SPARKPEN_*`) and the old
//! one second (`FIXGRAMMAR_*`), so existing dev setups, scripts and CI keep working.

/// `name` is the part after the prefix, e.g. `"TEST_FIX"`.
pub fn var(name: &str) -> Option<String> {
    std::env::var(format!("SPARKPEN_{name}")).or_else(|_| std::env::var(format!("FIXGRAMMAR_{name}"))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_name_wins_and_old_name_is_the_fallback() {
        std::env::remove_var("SPARKPEN_ENV_RS_T");
        std::env::remove_var("FIXGRAMMAR_ENV_RS_T");
        assert_eq!(var("ENV_RS_T"), None);
        std::env::set_var("FIXGRAMMAR_ENV_RS_T", "old");
        assert_eq!(var("ENV_RS_T").as_deref(), Some("old"));
        std::env::set_var("SPARKPEN_ENV_RS_T", "new");
        assert_eq!(var("ENV_RS_T").as_deref(), Some("new"));
        std::env::remove_var("SPARKPEN_ENV_RS_T");
        std::env::remove_var("FIXGRAMMAR_ENV_RS_T");
    }
}
