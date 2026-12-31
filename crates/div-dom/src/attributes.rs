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
//!
//! An attribute is identified by its namespace and local name. `setAttribute`,
//! `getAttribute` and `removeAttribute` look one up by its qualified name
//! instead, and take the first in the list. Both ways are here.

use crate::namespace::AttributeNamespace;

/// One attribute of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    namespace: AttributeNamespace,
    /// The qualified name, such as `xlink:href`.
    name: Box<str>,
    /// Where the local name starts in `name`: after the prefix and its colon.
    local_start: usize,
    value: String,
}

impl Attribute {
    /// The attribute's namespace.
    pub fn namespace(&self) -> AttributeNamespace {
        self.namespace
    }

    /// The qualified name, as DOM `Attr.name`: `xlink:href`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The local name, as DOM `Attr.localName`: `href` in `xlink:href`.
    pub fn local_name(&self) -> &str {
        &self.name[self.local_start..]
    }

    /// The namespace prefix, as DOM `Attr.prefix`: `xlink` in `xlink:href`.
    /// An attribute set without a namespace has none, whatever its name.
    pub fn prefix(&self) -> Option<&str> {
        let end = self.local_start.checked_sub(1)?;
        Some(&self.name[..end])
    }

    /// The attribute's value.
    pub fn value(&self) -> &str {
        &self.value
    }

    fn is(&self, namespace: AttributeNamespace, local_name: &str) -> bool {
        self.namespace == namespace && self.local_name() == local_name
    }
}

/// An element's attributes, in list order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attributes {
    entries: Vec<Attribute>,
}

impl Attributes {
    /// An empty attribute list.
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// The value of the first attribute whose qualified name is `name`.
    pub fn get(&self, name: &str) -> Option<&String> {
        self.find(name).map(|entry| &entry.value)
    }

    /// The first attribute whose qualified name is `name`.
    pub fn find(&self, name: &str) -> Option<&Attribute> {
        self.entries.iter().find(|entry| entry.name() == name)
    }

    /// The value of the attribute with this namespace and local name.
    pub fn get_ns(&self, namespace: AttributeNamespace, local_name: &str) -> Option<&String> {
        self.entries
            .iter()
            .find(|entry| entry.is(namespace, local_name))
            .map(|entry| &entry.value)
    }

    /// Whether an attribute named `name` is in the list.
    pub fn contains_key(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn push(&mut self, entry: Attribute) {
        // Reserve room for a class and an id on the first insertion.
        // Four slots can leave three large entries unused on most rows.
        if self.entries.capacity() == 0 {
            self.entries.reserve_exact(2);
        }
        self.entries.push(entry);
    }

    /// Set the first attribute whose qualified name is `name` to `value`. An
    /// existing attribute keeps its place and its old value is returned; a
    /// new one has no namespace and is appended.
    pub fn insert(&mut self, name: String, value: String) -> Option<String> {
        match self.entries.iter_mut().find(|entry| entry.name() == name) {
            Some(existing) => Some(std::mem::replace(&mut existing.value, value)),
            None => {
                self.push(Attribute {
                    namespace: AttributeNamespace::None,
                    name: name.into_boxed_str(),
                    local_start: 0,
                    value,
                });
                None
            }
        }
    }

    /// Set the attribute with this namespace and local name to `value`. An
    /// existing attribute keeps its place and its prefix, and its old value
    /// is returned; a new one is appended.
    pub fn insert_ns(
        &mut self,
        namespace: AttributeNamespace,
        prefix: Option<&str>,
        local_name: &str,
        value: String,
    ) -> Option<String> {
        let existing = self
            .entries
            .iter_mut()
            .find(|entry| entry.is(namespace, local_name));
        if let Some(existing) = existing {
            return Some(std::mem::replace(&mut existing.value, value));
        }
        let (name, local_start) = match prefix {
            Some(prefix) => (format!("{prefix}:{local_name}"), prefix.len() + 1),
            None => (local_name.to_owned(), 0),
        };
        self.push(Attribute {
            namespace,
            name: name.into_boxed_str(),
            local_start,
            value,
        });
        None
    }

    /// Remove the first attribute whose qualified name is `name` and return
    /// its value. The others keep their order.
    pub fn remove(&mut self, name: &str) -> Option<String> {
        let index = self.entries.iter().position(|entry| entry.name() == name)?;
        Some(self.entries.remove(index).value)
    }

    /// Remove the attribute with this namespace and local name and return
    /// its value. The others keep their order.
    pub fn remove_ns(&mut self, namespace: AttributeNamespace, local_name: &str) -> Option<String> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.is(namespace, local_name))?;
        Some(self.entries.remove(index).value)
    }

    /// The attributes as `(qualified name, value)` pairs, in list order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|entry| (entry.name(), entry.value.as_str()))
    }

    /// The attributes with their namespaces, in list order.
    pub fn entries(&self) -> &[Attribute] {
        &self.entries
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
    use crate::namespace::AttributeNamespace::{None as Null, XLink};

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
    #[test]
    fn a_namespace_tells_attributes_with_one_qualified_name_apart() {
        let mut attributes = Attributes::new();
        attributes.insert("xlink:href".into(), "plain".into());
        assert_eq!(
            attributes.insert_ns(XLink, Some("xlink"), "href", "link".into()),
            None
        );
        assert_eq!(names(&attributes), ["xlink:href", "xlink:href"]);
        let [plain, link] = attributes.entries() else {
            panic!("two attributes");
        };
        assert_eq!((plain.prefix(), plain.local_name()), (None, "xlink:href"));
        assert_eq!((link.prefix(), link.local_name()), (Some("xlink"), "href"));
        // The qualified name finds the first; the namespace finds its own.
        assert_eq!(attributes.get("xlink:href").unwrap(), "plain");
        assert_eq!(attributes.get_ns(XLink, "href").unwrap(), "link");
        assert_eq!(attributes.get_ns(Null, "href"), None);
        // An existing attribute keeps its prefix.
        attributes.insert_ns(XLink, None, "href", "again".into());
        assert_eq!(attributes.entries()[1].name(), "xlink:href");
        assert_eq!(attributes.remove("xlink:href").unwrap(), "plain");
        assert_eq!(attributes.remove_ns(Null, "href"), None);
        assert_eq!(attributes.remove_ns(XLink, "href").unwrap(), "again");
        assert!(attributes.is_empty());
    }
}
