//! flors' own zone budget against zbud6's CSV text. zbud6 prints each number with a
//! fixed count of significant digits (16 for MODFLOW 6.8.2 on Windows), so a computed
//! double is compared at the digits zbud6 printed: rounded there, it must give zbud6's text.
use flors::zonebudget::ZoneBudgetRun;

/// Significant digits and decimal exponent of a printed number; None for zero.
fn decimal(s: &str) -> Option<(String, i32)> {
    let s = s.trim().trim_start_matches(['+', '-']);
    let (mant, exp) = match s.find(['E', 'e', 'D', 'd']) {
        Some(i) => (&s[..i], s[i + 1..].parse::<i32>().unwrap_or(0)),
        None => (s, 0),
    };
    let point = mant.find('.').unwrap_or(mant.len()) as i32;
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let lead = digits.find(|c| c != '0')?;
    Some((digits[lead..].to_string(), exp + point - lead as i32 - 1))
}

/// `v` printed at the significant digits of `text` reads as `text`.
pub fn same_digits(v: f64, text: &str) -> bool {
    let negative = text.trim().starts_with('-');
    match decimal(text) {
        None => v == 0.0,
        Some((digits, exp)) => {
            let mine = format!("{:.*e}", digits.len() - 1, v.abs());
            let (m, e) = mine.split_once('e').unwrap();
            (v < 0.0) == negative && m.replace('.', "") == digits && e.parse::<i32>() == Ok(exp)
        }
    }
}

/// The computed run against zbud6's CSV text; Ok gives the count of numbers compared.
pub fn same_as_zbud6(run: &ZoneBudgetRun, csv: &str) -> Result<usize, String> {
    let mut lines = csv.lines().map(str::trim_end);
    let head: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    if head != run.header {
        return Err(format!("header {:?}, zbud6 {head:?}", run.header));
    }
    let rows: Vec<&str> = lines.filter(|l| !l.trim().is_empty()).collect();
    if rows.len() != run.rows.len() {
        return Err(format!("{} rows, zbud6 {}", run.rows.len(), rows.len()));
    }
    let mut n = 0;
    for (k, (r, line)) in run.rows.iter().zip(&rows).enumerate() {
        let f: Vec<&str> = line.split(',').collect();
        let ints = [r.kstp.to_string(), r.kper.to_string(), r.zone.to_string()];
        if f.len() != r.values.len() + 4 || f[1..4] != ints {
            return Err(format!(
                "row {k}: steps or zone differ from zbud6's {line:?}"
            ));
        }
        let numbers = std::iter::once(&r.totim).chain(&r.values);
        let texts = std::iter::once(f[0]).chain(f[4..].iter().copied());
        for (i, (v, t)) in numbers.zip(texts).enumerate() {
            if !same_digits(*v, t) {
                return Err(format!("row {k} field {i}: {v:?}, zbud6 printed {t}"));
            }
            n += 1;
        }
    }
    Ok(n)
}
