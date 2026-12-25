//! A small deterministic source scan.
//!
//! It looks for Rust constructs that can bypass the safe bounds checks:
//! `unsafe`, `get_unchecked`, `unwrap_unchecked`, `transmute`,
//! `from_raw_parts`, and paths written with `ptr::`. It does not detect a raw-pointer dereference written as `*`. It skips lines that start with `//` and ignores text inside double quotes.
//! It is a text scan, not a parser and not a proof. A hit is a place to
//! review. No hits does not mean the code is memory safe.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanHit {
    pub path: String,
    pub line: usize,
    pub pattern: &'static str,
    pub text: String,
}

const PATTERNS: [&str; 6] = [
    "unsafe",
    "get_unchecked",
    "unwrap_unchecked",
    "transmute",
    "from_raw_parts",
    "ptr::",
];

fn rust_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name == "target" || name == ".git" {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn strip_strings(line: &str) -> String {
    let mut out = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            out.push(' ');
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(' ');
            continue;
        }
        out.push(ch);
    }
    out
}

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn contains_token(line: &str, pattern: &str) -> bool {
    let mut start = 0;
    while let Some(found) = line[start..].find(pattern) {
        let at = start + found;
        let before_ok = at == 0 || !is_ident(line[..at].chars().next_back().unwrap());
        let end = at + pattern.len();
        let after_ok = end == line.len() || !is_ident(line[end..].chars().next().unwrap()) || pattern.ends_with(':');
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

pub fn scan_tree(root: &Path) -> Vec<ScanHit> {
    let mut files = Vec::new();
    if root.is_file() {
        files.push(root.to_path_buf());
    } else {
        rust_files(root, &mut files);
    }
    files.sort();
    let mut hits = Vec::new();
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let code = strip_strings(line);
            for pattern in PATTERNS {
                if contains_token(&code, pattern) {
                    hits.push(ScanHit {
                        path: file.display().to_string(),
                        line: index + 1,
                        pattern,
                        text: line.trim().to_string(),
                    });
                }
            }
        }
    }
    hits
}
