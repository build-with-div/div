//! An element's attribute list, in the order the DOM Standard gives it.
//!
//! The DOM Standard (section 4.9, "Interface `Element`") gives each element
//! an attribute list. Appending an attribute adds it at the end. Changing an
//! existing attribute's value keeps its place. Removing an attribute takes
//! it out of the list, so adding it again appends it. `getAttributeNames()`
//! and `attributes` report the list in this order.
//!
//! Names are stored as given: callers that follow HTML's rules lowercase the
//! ASCII letters of a name before they call in. An element has few
//! attributes, so lookups scan the list.

/// An element's attributes as `(name, value)` pairs, in list order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attributes {
    entries: Vec<(String, String)>,
}

impl Attributes {
    /// An empty attribute list.
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// The value of the attribute named `name`, if there is one.
    pub fn get(&self, name: &str) -> Option<&String> {
        self.entries
            .iter()
            .find(|(entry, _)| entry == name)
            .map(|(_, value)| value)
    }

    /// Whether an attribute named `name` is in the list.
    pub fn contains_key(&self, name: &str) -> bool {
        self.entries.iter().any(|(entry, _)| entry == name)
    }

    /// Set the attribute named `name` to `value`. An existing attribute keeps
    /// its place and its old value is returned; a new one is appended.
    pub fn insert(&mut self, name: String, value: String) -> Option<String> {
        match self.entries.iter_mut().find(|(entry, _)| *entry == name) {
            Some((_, existing)) => Some(std::mem::replace(existing, value)),
            None => {
                self.entries.push((name, value));
                None
            }
        }
    }

    /// Remove the attribute named `name` and return its value. The others
    /// keep their order.
    pub fn remove(&mut self, name: &str) -> Option<String> {
        let index = self.entries.iter().position(|(entry, _)| entry == name)?;
        Some(self.entries.remove(index).1)
    }

    /// The attributes as `(name, value)` pairs, in list order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The number of attributes.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the element has no attributes.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::Attributes;

    fn names(attributes: &Attributes) -> Vec<&str> {
        attributes.iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn new_names_append_and_existing_names_keep_their_place() {
        let mut attributes = Attributes::new();
        assert_eq!(attributes.insert("b".into(), "1".into()), None);
        assert_eq!(attributes.insert("a".into(), "2".into()), None);
        assert_eq!(attributes.insert("c".into(), "3".into()), None);
        assert_eq!(attributes.insert("a".into(), "4".into()), Some("2".into()));
        assert_eq!(names(&attributes), ["b", "a", "c"]);
        assert_eq!(attributes.get("a").map(String::as_str), Some("4"));
        assert!(attributes.contains_key("c"));
        assert!(!attributes.contains_key("d"));
        assert_eq!(attributes.len(), 3);
    }

    #[test]
    fn removal_keeps_the_order_and_a_re_add_goes_last() {
        let mut attributes = Attributes::new();
        for name in ["a", "b", "c"] {
            attributes.insert(name.into(), String::new());
        }
        assert_eq!(attributes.remove("a"), Some(String::new()));
        assert_eq!(attributes.remove("a"), None);
        assert_eq!(names(&attributes), ["b", "c"]);
        attributes.insert("a".into(), "again".into());
        assert_eq!(names(&attributes), ["b", "c", "a"]);
        assert!(!attributes.is_empty());
    }
}
