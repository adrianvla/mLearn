//! Plain text tables, and means with their error.

pub fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = (0..head.len())
        .map(|at| {
            let cells = rows.iter().map(|row| row[at].len());
            cells.max().unwrap_or(0).max(head[at].len())
        })
        .collect();
    let line = |cells: Vec<&str>| {
        let padded = cells.iter().zip(&widths);
        let padded = padded.map(|(cell, width)| format!("{cell:<width$}"));
        let line = padded.collect::<Vec<_>>().join("  ");
        format!("{}\n", line.trim_end())
    };
    let mut out = line(head.to_vec());
    for row in rows {
        out += &line(row.iter().map(String::as_str).collect());
    }
    out
}

pub fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// The mean and its standard error. One value alone has an endless error.
pub fn mean_and_error(values: &[f64]) -> (f64, f64) {
    let middle = mean(values);
    if values.len() < 2 {
        return (middle, f64::INFINITY);
    }
    let count = values.len() as f64;
    let spread: f64 = values.iter().map(|value| (value - middle).powi(2)).sum();
    (middle, (spread / (count - 1.0) / count).sqrt())
}

pub fn or_never(value: Option<usize>) -> String {
    value.map_or_else(|| "never".to_owned(), |value| value.to_string())
}
