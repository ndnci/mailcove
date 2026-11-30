//! Small shared helpers.

use crate::error::{ApiError, ApiResult};

/// Case-insensitive glob match supporting `*` (any run) and `?` (one character).
pub fn glob_match(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let v: Vec<char> = value.to_lowercase().chars().collect();
    let (mut pi, mut vi) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = vi;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            vi = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// `My Project!` → `my-project`.
pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    for c in input.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    out.chars().take(48).collect()
}

pub fn validate_slug(slug: &str) -> ApiResult<()> {
    let ok = !slug.is_empty()
        && slug.len() <= 48
        && slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !slug.starts_with('-')
        && !slug.ends_with('-');
    if ok {
        Ok(())
    } else {
        Err(ApiError::validation("slug must be 1-48 characters of a-z, 0-9 and '-'"))
    }
}

pub fn validate_name(name: &str) -> ApiResult<()> {
    if name.trim().is_empty() || name.chars().count() > 100 {
        return Err(ApiError::validation("name must be 1-100 characters"));
    }
    Ok(())
}

pub fn validate_email(email: &str) -> ApiResult<()> {
    let valid = email.len() <= 254
        && email.split_once('@').map(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.')).unwrap_or(false)
        && !email.chars().any(char::is_whitespace);
    if valid {
        Ok(())
    } else {
        Err(ApiError::validation("invalid email address"))
    }
}

pub fn validate_password(password: &str) -> ApiResult<()> {
    if password.chars().count() < 10 || password.len() > 1024 {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "auth.weak_password",
            "password must be at least 10 characters",
        ));
    }
    Ok(())
}

pub fn json_vec(value: &str) -> Vec<String> {
    serde_json::from_str(value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob() {
        assert!(glob_match("*@ci-42.test", "Bob@CI-42.test"));
        assert!(glob_match("user+?@x.io", "user+a@x.io"));
        assert!(!glob_match("*@ci-42.test", "bob@ci-43.test"));
        assert!(glob_match("*", ""));
        assert!(glob_match("a*b*c", "aXXbYYc"));
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("  My Project!! v2 "), "my-project-v2");
        assert!(validate_slug("ok-1").is_ok());
        assert!(validate_slug("-bad").is_err());
        assert!(validate_slug("Bad").is_err());
    }
}
