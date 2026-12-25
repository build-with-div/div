//! Custom properties and `var()` at computed-value time (RFC 0014 step 4).
//!
//! This matches Chromium 147's cascade (`style_cascade.cc`, BSD, ledger
//! L0216):
//! - every unregistered custom property inherits, and the element's winning
//!   declarations apply on top;
//! - a reference is resolved on demand, and a lock stack finds cycles:
//!   every property in a cycle is guaranteed-invalid, while one that only
//!   references a cycle falls back like any other invalid reference;
//! - a custom property whose value is exactly a CSS-wide keyword acts as
//!   that keyword (`initial` is guaranteed-invalid, the others inherit);
//! - a standard declaration with `var()` is substituted against the
//!   element's computed custom properties and parsed with the property's
//!   grammar. A failure at either step makes it `unset`.
//!
//! Substitution writes `/**/` between tokens that would otherwise merge, as
//! Chromium 147 does (see `div_style::UnparsedValue`).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use div_style::math::MathResolver;
use div_style::registered_property::{PropertyRegistration, PropertySyntax};

use div_style::{
    expand_substituted, parse_substituted, AuthoredStyleContribution, AuthoredStyleDeclarations,
    CssWideKeyword, CustomProperties, CustomValue, Longhands, StyleProperty, StyleValue,
    UnparsedValue,
};

/// Whether `value` is resolved only when the style is computed: a CSS-wide
/// keyword or a value with `var()`. The cascade takes these; animations and
/// presentational hints do not.
pub(crate) fn is_cascade_value(value: &StyleValue) -> bool {
    matches!(value, StyleValue::Wide(_) | StyleValue::Unparsed(_))
}

/// The element's computed custom properties, and its declarations with
/// every `var()` replaced by a typed value or `unset`.
pub(crate) fn substitute<'a>(
    declarations: &'a AuthoredStyleDeclarations,
    parent: &CustomProperties,
    registered: &Registered,
    lengths: &MathResolver,
) -> (CustomProperties, Cow<'a, [AuthoredStyleContribution]>) {
    let custom = if declarations.custom().is_empty() && registered.is_empty() {
        parent.clone()
    } else {
        let mut resolver = Resolver {
            registered,
            lengths,
            declared: declarations
                .custom()
                .iter()
                .map(|declaration| (declaration.name().as_str(), declaration.value()))
                .collect(),
            parent,
            done: HashMap::new(),
            stack: Vec::new(),
            cyclic: HashSet::new(),
        };
        // A registered property has a value everywhere, declared or not.
        let undeclared = registered
            .keys()
            .filter_map(|name| div_style::CustomPropertyName::new(name).ok());
        let names: Vec<_> = declarations
            .custom()
            .iter()
            .map(|declaration| declaration.name().clone())
            .chain(undeclared)
            .collect();
        let changes: Vec<_> = names
            .into_iter()
            .map(|name| {
                let value = resolver.resolve(name.as_str());
                (name, value)
            })
            .collect();
        parent.with_changes(changes)
    };
    let contributions = declarations.contributions();
    if !contributions
        .iter()
        .any(|contribution| matches!(contribution.value(), StyleValue::Unparsed(_)))
    {
        return (custom, Cow::Borrowed(contributions));
    }
    let mut expansions = Vec::new();
    let substituted = contributions
        .iter()
        .map(|contribution| match contribution.value() {
            StyleValue::Unparsed(value) => contribution.with_value(typed(
                contribution.property(),
                value,
                &custom,
                &mut expansions,
            )),
            _ => contribution.clone(),
        })
        .collect();
    (custom, Cow::Owned(substituted))
}

/// `expansions` keeps what each of the element's shorthands expanded to: the
/// same text pends on every longhand, and is expanded once.
fn typed<'a>(
    property: StyleProperty,
    value: &'a UnparsedValue,
    custom: &CustomProperties,
    expansions: &mut Vec<(&'a UnparsedValue, Option<Longhands>)>,
) -> StyleValue {
    let substitute = || value.substitute(&mut |name| custom.get_shared(name));
    let typed = match value.shorthand() {
        None => substitute().and_then(|text| parse_substituted(property, text.as_str()).ok()),
        Some(shorthand) => {
            let known = expansions.iter().position(|(other, _)| *other == value);
            let index = known.unwrap_or_else(|| {
                let expansion =
                    substitute().and_then(|text| expand_substituted(shorthand, text.as_str()).ok());
                expansions.push((value, expansion));
                expansions.len() - 1
            });
            expansions[index].1.as_ref().and_then(|longhands| {
                longhands
                    .iter()
                    .find(|(longhand, _)| *longhand == property)
                    .map(|(_, value)| value.clone())
            })
        }
    };
    typed.unwrap_or(StyleValue::Wide(CssWideKeyword::Unset))
}

/// The `@property` registrations by name.
pub(crate) type Registered = BTreeMap<String, PropertyRegistration>;

/// Whether a declaration of a registered property may hold a length that
/// depends on the element's own font.
pub(crate) fn reads_font(
    declarations: &AuthoredStyleDeclarations,
    registered: &Registered,
) -> bool {
    !registered.is_empty()
        && declarations.custom().iter().any(|declaration| {
            registered
                .get(declaration.name().as_str())
                .is_some_and(|rule| rule.syntax != PropertySyntax::Universal)
        })
}

struct Resolver<'a> {
    registered: &'a Registered,
    lengths: &'a MathResolver,
    declared: HashMap<&'a str, &'a UnparsedValue>,
    parent: &'a CustomProperties,
    done: HashMap<String, Option<CustomValue>>,
    stack: Vec<String>,
    cyclic: HashSet<String>,
}

impl Resolver<'_> {
    fn initial(&self, name: &str) -> Option<CustomValue> {
        let initial = self.registered.get(name)?.initial.as_ref()?;
        Some(CustomValue::new(initial))
    }

    /// The value without a declaration: inherited, or for a property
    /// registered with `inherits: false` the initial one.
    fn unset(&self, name: &str) -> Option<CustomValue> {
        let inherits = self.registered.get(name).is_none_or(|rule| rule.inherits);
        inherits
            .then(|| self.parent.get_shared(name))
            .flatten()
            .or_else(|| self.initial(name))
    }

    /// `name`'s computed value, or `None` when it is guaranteed-invalid.
    fn resolve(&mut self, name: &str) -> Option<CustomValue> {
        if let Some(value) = self.done.get(name) {
            return value.clone();
        }
        let Some(value) = self.declared.get(name).copied() else {
            return self.unset(name);
        };
        if let Some(position) = self.stack.iter().position(|entry| entry == name) {
            self.cyclic.extend(self.stack[position..].iter().cloned());
            return None;
        }
        let result = match value.wide_keyword() {
            Some(CssWideKeyword::Initial) => self.initial(name),
            Some(CssWideKeyword::Inherit) => {
                self.parent.get_shared(name).or_else(|| self.initial(name))
            }
            Some(_) => self.unset(name),
            None => {
                self.stack.push(name.to_owned());
                let value = value.substitute(&mut |reference| self.resolve(reference));
                self.stack.pop();
                match (value, self.registered.get(name)) {
                    (value, None) => value.map(CustomValue::trimmed),
                    // Invalid at computed-value time is `unset`, also when
                    // the value does not match the syntax.
                    (value, Some(rule)) => value
                        .and_then(|value| rule.syntax.compute(value.as_str(), self.lengths))
                        .map(|text| CustomValue::new(&text))
                        .or_else(|| self.unset(name)),
                }
            }
        };
        let result = if self.cyclic.contains(name) {
            self.registered.get(name).and_then(|_| self.unset(name))
        } else {
            result
        };
        self.done.insert(name.to_owned(), result.clone());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::Shorthand;

    #[test]
    fn a_shorthand_with_var_is_expanded_once_for_all_its_longhands() {
        let custom = CustomProperties::default();
        let pending = |shorthand: Shorthand, text| {
            let value = UnparsedValue::parse(text).unwrap().in_shorthand(shorthand);
            // Each longhand has its own copy, as `style!` constructs it.
            vec![value; shorthand.longhands().len()]
        };
        let cases = [
            (Shorthand::Border, "var(--a, 2px) solid", "2px solid"),
            (Shorthand::BorderTop, "var(--a, 2px) solid", "2px solid"),
            (Shorthand::Margin, "var(--a, 1px) 2px", "1px 2px"),
        ];
        let values: Vec<_> = cases.iter().map(|case| pending(case.0, case.1)).collect();
        let invalid = pending(Shorthand::Margin, "var(--a)");
        let mut expansions = Vec::new();
        for ((shorthand, _, text), values) in cases.iter().zip(&values) {
            let typed: Vec<_> = shorthand
                .longhands()
                .iter()
                .zip(values)
                .map(|(&property, value)| {
                    (property, typed(property, value, &custom, &mut expansions))
                })
                .collect();
            let mut direct = shorthand.expand(text).unwrap();
            direct.sort_by_key(|(property, _)| {
                shorthand.longhands().iter().position(|one| one == property)
            });
            assert_eq!(typed, direct);
        }
        assert_eq!(expansions.len(), cases.len());
        for (&property, value) in Shorthand::Margin.longhands().iter().zip(&invalid) {
            assert_eq!(
                typed(property, value, &custom, &mut expansions),
                StyleValue::Wide(CssWideKeyword::Unset)
            );
        }
        assert_eq!(expansions.len(), cases.len() + 1);
    }
}
