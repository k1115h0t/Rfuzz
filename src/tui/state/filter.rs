//! Display-side result filtering (never mutates engine matcher).
use crate::output::OutputRecord;
use regex::Regex;

#[derive(Clone, Debug)]
enum NumOp {
    Eq(usize),
    Gt(usize),
    Lt(usize),
    Range(usize, usize),
}

impl NumOp {
    fn parse(raw: &str) -> Result<Self, String> {
        if let Some(rest) = raw.strip_prefix('>') {
            rest.parse::<usize>()
                .map(Self::Gt)
                .map_err(|_| format!("invalid number: {raw}"))
        } else if let Some(rest) = raw.strip_prefix('<') {
            rest.parse::<usize>()
                .map(Self::Lt)
                .map_err(|_| format!("invalid number: {raw}"))
        } else if let Some((a, b)) = raw.split_once('-') {
            let lo = a
                .parse::<usize>()
                .map_err(|_| format!("invalid range: {raw}"))?;
            let hi = b
                .parse::<usize>()
                .map_err(|_| format!("invalid range: {raw}"))?;
            Ok(Self::Range(lo, hi))
        } else {
            raw.parse::<usize>()
                .map(Self::Eq)
                .map_err(|_| format!("invalid number: {raw}"))
        }
    }

    fn matches(&self, val: usize) -> bool {
        match *self {
            Self::Eq(n) => val == n,
            Self::Gt(n) => val > n,
            Self::Lt(n) => val < n,
            Self::Range(lo, hi) => val >= lo && val <= hi,
        }
    }
}

#[derive(Clone, Debug)]
struct NumSpec {
    negated: bool,
    ops: Vec<NumOp>,
}

impl NumSpec {
    fn parse(raw: &str, negated: bool) -> Result<Self, String> {
        let mut ops = Vec::new();
        for part in raw.split(',').filter(|p| !p.is_empty()) {
            ops.push(NumOp::parse(part)?);
        }
        if ops.is_empty() {
            return Err("empty numeric filter".to_string());
        }
        Ok(Self { negated, ops })
    }

    fn matches(&self, val: usize) -> bool {
        let any = self.ops.iter().any(|op| op.matches(val));
        if self.negated {
            !any
        } else {
            any
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ResultFilter {
    status: Vec<NumSpec>,
    size: Vec<NumSpec>,
    words: Vec<NumSpec>,
    lines: Vec<NumSpec>,
    time: Vec<NumSpec>,
    terms: Vec<String>,
    regex: Option<Regex>,
    marked_only: bool,
    pub excluded_sigs: Vec<(u16, usize, usize, usize)>,
}

impl ResultFilter {
    pub fn parse(query: &str) -> Result<Self, String> {
        let mut filter = Self::default();
        for token in query.split_whitespace() {
            if token == "★" || token == "*" {
                filter.marked_only = true;
                continue;
            }
            let (neg, body) = match token.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, token),
            };
            if let Some(v) = body.strip_prefix("s:") {
                filter.status.push(NumSpec::parse(v, neg)?);
            } else if let Some(v) = body.strip_prefix("size:") {
                filter.size.push(NumSpec::parse(v, neg)?);
            } else if let Some(v) = body.strip_prefix("w:") {
                filter.words.push(NumSpec::parse(v, neg)?);
            } else if let Some(v) = body.strip_prefix("l:") {
                filter.lines.push(NumSpec::parse(v, neg)?);
            } else if let Some(v) = body.strip_prefix("t:") {
                filter.time.push(NumSpec::parse(v, neg)?);
            } else if let Some(rest) = token.strip_prefix("re:/") {
                let (pat, ci) = if let Some(p) = rest.strip_suffix("/i") {
                    (p, true)
                } else if let Some(p) = rest.strip_suffix('/') {
                    (p, false)
                } else {
                    return Err(format!("invalid regex syntax: {token}"));
                };
                let expr = if ci {
                    format!("(?i){pat}")
                } else {
                    pat.to_string()
                };
                let re = Regex::new(&expr).map_err(|e| format!("invalid regex: {e}"))?;
                filter.regex = Some(re);
            } else if !token.is_empty() {
                filter.terms.push(token.to_ascii_lowercase());
            }
        }
        Ok(filter)
    }

    pub fn is_empty(&self) -> bool {
        self.status.is_empty()
            && self.size.is_empty()
            && self.words.is_empty()
            && self.lines.is_empty()
            && self.time.is_empty()
            && self.terms.is_empty()
            && self.regex.is_none()
            && !self.marked_only
            && self.excluded_sigs.is_empty()
    }

    pub fn hide_signature(&mut self, sig: (u16, usize, usize, usize)) {
        if !self.excluded_sigs.contains(&sig) {
            self.excluded_sigs.push(sig);
        }
    }

    pub fn matches(&self, record: &OutputRecord, marked: bool) -> bool {
        if self.marked_only && !marked {
            return false;
        }
        let sig = (record.status, record.size, record.words, record.lines);
        if self.excluded_sigs.contains(&sig) {
            return false;
        }
        if !self.status.iter().all(|s| s.matches(record.status as usize)) {
            return false;
        }
        if !self.size.iter().all(|s| s.matches(record.size)) {
            return false;
        }
        if !self.words.iter().all(|s| s.matches(record.words)) {
            return false;
        }
        if !self.lines.iter().all(|s| s.matches(record.lines)) {
            return false;
        }
        if !self
            .time
            .iter()
            .all(|s| s.matches(record.time_ms as usize))
        {
            return false;
        }
        if !self.terms.is_empty() || self.regex.is_some() {
            let haystack = format!(
                "{} {} {}",
                record.url,
                record.input,
                record.title.as_deref().unwrap_or("")
            );
            let lower = haystack.to_ascii_lowercase();
            if self.terms.iter().any(|t| !lower.contains(t)) {
                return false;
            }
            if let Some(re) = &self.regex {
                if !re.is_match(&haystack) {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::signature::ResponseSignature;
    use std::collections::BTreeMap;

    fn rec(status: u16, size: usize, url: &str, input: &str) -> OutputRecord {
        OutputRecord::new(
            url.to_string(),
            input.to_string(),
            BTreeMap::new(),
            &ResponseSignature {
                status,
                size,
                words: 10,
                lines: 2,
                elapsed_ms: 45,
                location: None,
                title: Some("Admin Panel".to_string()),
                body_hash: 99,
            },
        )
    }

    #[test]
    fn parses_ranges_negation_terms_regex_and_marks() {
        let mut f = ResultFilter::parse("s:200,301-302 !size:0 t:<100 admin re:/panel/i").unwrap();
        assert!(f.matches(&rec(200, 120, "https://a/admin", "FUZZ=admin"), false));
        assert!(f.matches(&rec(302, 120, "https://a/admin", "FUZZ=admin"), false));
        assert!(!f.matches(&rec(404, 120, "https://a/admin", "FUZZ=admin"), false));
        assert!(!f.matches(&rec(200, 0, "https://a/admin", "FUZZ=admin"), false));
        f.hide_signature((200, 120, 10, 2));
        assert!(!f.matches(&rec(200, 120, "https://a/admin", "FUZZ=admin"), false));
        assert!(ResultFilter::parse("size:>abc").is_err());
    }
}
