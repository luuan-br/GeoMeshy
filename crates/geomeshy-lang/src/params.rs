//! Tunable numbers of a script: top-level `const NAME = <number>;` lines. The desktop app
//! shows them as sliders and rebuilds with [`apply_params`], which rewrites only the value.

/// One top-level numeric constant.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: f64,
    /// Written without a decimal point (Rhai `INT`); a slider must keep it whole.
    pub int: bool,
    /// The line, counted from 1.
    pub line: usize,
}

/// `(name, value text, byte range of the value)` for a top-level numeric const line.
fn parse(line: &str) -> Option<(&str, &str, std::ops::Range<usize>)> {
    let rest = line
        .strip_prefix("export const ")
        .or_else(|| line.strip_prefix("const "))?;
    let off = line.len() - rest.len();
    let eq = rest.find('=')?;
    let name = rest[..eq].trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let after = &rest[eq + 1..];
    let lead = after.len() - after.trim_start().len();
    let start = off + eq + 1 + lead;
    let body = &line[start..];
    let end = body.find(';')?;
    let value = body[..end].trim_end();
    let ok = !value.is_empty()
        && value.parse::<f64>().is_ok()
        && value.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | '_' | 'e' | 'E'));
    ok.then_some((name, value, start..start + value.len()))
}

/// Numeric top-level constants, in file order.
pub fn params(src: &str) -> Vec<Param> {
    src.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let (name, v, _) = parse(l)?;
            Some(Param {
                name: name.to_string(),
                value: v.replace('_', "").parse().ok()?,
                int: !v.contains(['.', 'e', 'E']),
                line: i + 1,
            })
        })
        .collect()
}

/// The source with the given constants set to new values. Unknown names are ignored;
/// an integer constant gets its value rounded so the script keeps its types.
pub fn apply_params(src: &str, values: &[(String, f64)]) -> String {
    let mut out = String::with_capacity(src.len());
    for l in src.split_inclusive('\n') {
        let line = l.trim_end_matches(['\n', '\r']);
        let hit = parse(line).and_then(|(name, v, r)| {
            let (_, x) = values.iter().find(|(n, _)| n == name)?;
            let text = if v.contains(['.', 'e', 'E']) {
                let t = format!("{x}");
                if t.contains(['.', 'e', 'E', 'N', 'i']) { t } else { format!("{t}.0") }
            } else {
                format!("{}", x.round() as i64)
            };
            Some(format!("{}{}{}", &line[..r.start], text, &l[r.end..]))
        });
        out.push_str(hit.as_deref().unwrap_or(l));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "const SEED = 7;\nconst R = 2.5; // raio\nconst TITLE = \"x\";\n  const IN = 3;\nexport const K = -0.25;\nfn build() { const Z = 1; }\n";

    #[test]
    fn finds_numeric_top_level_consts() {
        let p = params(SRC);
        let names: Vec<_> = p.iter().map(|x| (x.name.as_str(), x.value, x.int, x.line)).collect();
        assert_eq!(names, vec![("SEED", 7.0, true, 1), ("R", 2.5, false, 2), ("K", -0.25, false, 5)]);
    }

    #[test]
    fn rewrites_only_the_values() {
        let s = apply_params(SRC, &[("SEED".into(), 8.6), ("R".into(), 3.0), ("K".into(), 0.5)]);
        assert!(s.starts_with("const SEED = 9;\nconst R = 3.0; // raio\n"));
        assert!(s.contains("export const K = 0.5;\n"));
        assert!(s.contains("  const IN = 3;"));
    }
}
