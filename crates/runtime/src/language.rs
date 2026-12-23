use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::{LevelScale, TextColoring};
use serde_json::Value;

/// Level scales and colours name only things of the declaring package.
pub(super) fn check_display(
    package: &str,
    scales: &Option<Vec<LevelScale>>,
    coloring: &Option<TextColoring>,
) -> Result<(), Failure> {
    let mut names = std::collections::BTreeSet::new();
    let scales = scales.as_deref().unwrap_or_default();
    if scales.len() > 16
        || scales.iter().any(|scale| {
            !scale.id.starts_with(&format!("{package}:"))
                || scale.id.len() > 512
                || !names.insert(&scale.id)
                || scale.label.is_empty()
                || scale.label.len() > 128
                || scale.attribution.is_empty()
                || scale.attribution.len() > 2048
        })
    {
        return Err(Failure::Operation("Invalid package level scales".into()));
    }
    if coloring
        .as_ref()
        .is_some_and(|coloring| !valid_text_coloring(package, coloring))
    {
        return Err(Failure::Operation("Invalid package text coloring".into()));
    }
    Ok(())
}

/// A coloring may only name properties core can resolve generically, and only
/// labels inside the declaring package's namespace.
fn valid_text_coloring(package: &str, coloring: &TextColoring) -> bool {
    let fraction = |value: f64| value.is_finite() && (0.0..=1.0).contains(&value);
    let namespace = format!("{package}:");
    !coloring.layers.is_empty()
        && coloring.layers.len() <= 8
        && fraction(coloring.known_fade)
        && fraction(coloring.ink)
        && coloring.layers.iter().all(|layer| {
            fraction(layer.weight)
                && layer.weight > 0.0
                && (layer.property == "contour"
                    || layer
                        .property
                        .strip_prefix("label:")
                        .or_else(|| layer.property.strip_prefix("property:"))
                        .is_some_and(|prefix| {
                            prefix.starts_with(&namespace) && prefix.len() <= 512
                        }))
        })
}

impl LanguageWork {
    pub(super) fn invoke(&self, capability: &str, input: Value) -> Result<Value, Failure> {
        self.cancellation.invoke(&self.package, capability, input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_coloring_names_only_generic_properties_inside_its_package() {
        let coloring = |property: &str, weight: f64, known_fade: f64| TextColoring {
            layers: vec![mlearn_core::TextColorLayer {
                property: property.into(),
                weight,
            }],
            known_fade,
            ink: 0.4,
        };
        let valid = |value: &TextColoring| valid_text_coloring("org.example", value);
        assert!(valid(&coloring("contour", 1.0, 0.8)));
        assert!(valid(&coloring("label:org.example:pos", 0.5, 0.0)));
        assert!(!valid(&coloring("label:org.other:pos", 0.5, 0.8)));
        assert!(valid(&coloring("property:org.example:pos", 0.5, 0.8)));
        assert!(!valid(&coloring("property:org.other:pos", 0.5, 0.8)));
        assert!(!valid(&coloring("script", 1.0, 0.8)));
        assert!(!valid(&coloring("contour", 0.0, 0.8)));
        assert!(!valid(&coloring("contour", 1.0, f64::NAN)));
        assert!(!valid(&coloring("contour", 1.0, 1.5)));
        assert!(!valid(&TextColoring {
            layers: Vec::new(),
            known_fade: 0.5,
            ink: 0.4,
        }));
    }
}
