// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX XML Encoding/Decoding.
//!
//! XML format follows the structure:
//!     {"tag": {"attrs": {...}, "value": ...}}
//!
//! Where:
//! - attrs: dict of attributes (hydrated with type suffixes)
//! - value: scalar, dict of children, list, or None
//!
//! Type suffixes are used in both text content and attributes:
//!     <price>100.50::N</price>
//!     <order id="123::L" created="2025-01-15::D">...</order>
//!
//! Python uses `xml.etree.ElementTree`: `ET.Element`, `ET.tostring` and
//! `ET.fromstring`. Rust has a stand-in for each of them in this module.
//! `fromstring` reads with roxmltree.

use indexmap::IndexMap;

use crate::decode::from_tytx;
use crate::encode::{to_tytx, Encoded};
use crate::error::{Error, Result};
use crate::registry::Registry;
use crate::value::Value;

/// Rust stand-in for `xml.etree.ElementTree.Element`: the tag, the
/// attributes in insertion order, the text before the first child
/// (`element.text`) and the child elements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Element {
    /// Python `element.tag`. A namespaced tag is "{uri}local".
    pub tag: String,
    /// Python `element.attrib`.
    pub attrib: IndexMap<String, String>,
    /// Python `element.text`.
    pub text: Option<String>,
    /// Python `list(element)`.
    pub children: Vec<Element>,
}

impl Element {
    /// Python `ET.Element(tag)`.
    pub fn new(tag: &str) -> Element {
        Element {
            tag: tag.to_string(),
            ..Element::default()
        }
    }
}

/// Python `ElementTree._escape_cdata`.
fn escape_cdata(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Python `ElementTree._escape_attrib`.
fn escape_attrib(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#09;")
}

/// Python `ET.tostring(element, encoding="unicode")`: no declaration,
/// short empty elements ("<tag />"), the text before the children.
pub fn tostring(element: &Element) -> String {
    let mut out = String::new();
    serialize_xml(element, &mut out);
    out
}

/// Python `ElementTree._serialize_xml`.
fn serialize_xml(element: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&element.tag);
    for (k, v) in &element.attrib {
        out.push_str(&format!(" {}=\"{}\"", k, escape_attrib(v)));
    }
    let text = element.text.as_deref().unwrap_or("");
    if !text.is_empty() || !element.children.is_empty() {
        out.push('>');
        out.push_str(&escape_cdata(text));
        for child in &element.children {
            serialize_xml(child, out);
        }
        out.push_str(&format!("</{}>", element.tag));
    } else {
        out.push_str(" />");
    }
}

/// Python `ET.fromstring(data)`. The ParseError text comes from roxmltree.
pub fn fromstring(data: &str) -> Result<Element> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(data, options)
        .map_err(|e| Error::ParseError(e.to_string()))?;
    Ok(element_from_node(document.root_element()))
}

/// The ElementTree tree builder: one roxmltree element as an `Element`.
/// Comments and processing instructions are skipped, as the default
/// ElementTree parser skips them.
fn element_from_node(node: roxmltree::Node) -> Element {
    let qualified = |namespace: Option<&str>, name: &str| match namespace {
        Some(uri) => format!("{{{uri}}}{name}"),
        None => name.to_string(),
    };
    let mut element = Element::new(&qualified(
        node.tag_name().namespace(),
        node.tag_name().name(),
    ));
    for attribute in node.attributes() {
        element.attrib.insert(
            qualified(attribute.namespace(), attribute.name()),
            attribute.value().to_string(),
        );
    }
    let mut text: Option<String> = None;
    for child in node.children() {
        if child.is_element() {
            element.children.push(element_from_node(child));
        } else if child.is_text() && element.children.is_empty() {
            text.get_or_insert_with(String::new)
                .push_str(child.text().unwrap_or(""));
        }
    }
    element.text = text;
    element
}

/// Check if item is a valid XML element format: {tag: {"value": ...}}
///
/// A valid XML element is a dict with exactly one key (the tag),
/// whose value is a dict containing at least a "value" key.
fn is_xml_element(item: &Value) -> bool {
    let Value::Dict(item) = item else {
        return false;
    };
    if item.len() != 1 {
        return false;
    }
    let (_, item_data) = item.first().expect("one entry");
    matches!(item_data, Value::Dict(d) if d.contains_key("value"))
}

/// The single (tag, data) entry of an item that `is_xml_element` accepted.
/// Python: `next(iter(item.items()))`.
fn first_item(item: &Value) -> (&str, &IndexMap<String, Value>) {
    let Value::Dict(item) = item else {
        unreachable!("is_xml_element accepted the item")
    };
    let (tag, data) = item.first().expect("is_xml_element accepted the item");
    let Value::Dict(data) = data else {
        unreachable!("is_xml_element accepted the item")
    };
    (tag, data)
}

/// Protect literal type markers before the XML serializer escapes the text.
fn xml_text(registry: &Registry, value: &Value, attribute: bool) -> Result<String> {
    if let Value::Str(text) = value {
        if text.contains("::") {
            return Ok(format!("{text}::T"));
        }
    }
    let force_suffix = attribute || matches!(value, Value::Null);
    Ok(to_tytx(registry, value, None, false, false, force_suffix)?.cast_str())
}

/// Serialize a dict with 'value' key (and optional 'attrs') to XML element.
///
/// Args:
///     tag: Element tag name
///     data: Dict with 'value' key and optional 'attrs' key
///
/// Returns:
///     XML Element
fn serialize_element(
    registry: &Registry,
    tag: &str,
    data: &IndexMap<String, Value>,
) -> Result<Element> {
    let mut element = Element::new(tag);

    let empty = IndexMap::new();
    let attrs = match data.get("attrs") {
        None => &empty,
        Some(Value::Dict(attrs)) => attrs,
        Some(other) => {
            return Err(Error::AttributeError(format!(
                "'{}' object has no attribute 'items'",
                other.type_name()
            )))
        }
    };
    let value = &data["value"];

    // Set attributes
    for (attr_name, attr_value) in attrs {
        element
            .attrib
            .insert(attr_name.clone(), xml_text(registry, attr_value, true)?);
    }

    // Set value
    if let Value::List(items) = value {
        // List of children
        for item in items {
            if is_xml_element(item) {
                let (item_tag, item_data) = first_item(item);
                let child_element = serialize_element(registry, item_tag, item_data)?;
                element.children.push(child_element);
            } else {
                element.text = Some(xml_text(registry, value, false)?);
                break;
            }
        }
    } else if !matches!(value, Value::Str(text) if text.is_empty()) {
        element.text = Some(xml_text(registry, value, false)?);
    }

    Ok(element)
}

/// Encode a value to TYTX XML string.
///
/// Args:
///     value: Data to encode
///
/// Returns:
///     XML string with typed values marked
pub fn to_xml(registry: &Registry, value: &Value) -> Result<String> {
    // Check if value is valid XML element format
    if is_xml_element(value) {
        // Valid XML format: {tag: {"value": ...}}
        let (root_tag, root_data) = first_item(value);
        let element = serialize_element(registry, root_tag, root_data)?;
        Ok(tostring(&element).replace('\r', "&#13;"))
    } else {
        // The entire typed payload is XML text. Preserve CR across XML line normalization.
        let payload = xml_text(registry, value, false)?;
        Ok(escape_cdata(&payload).replace('\r', "&#13;"))
    }
}

/// Deserialize XML element to dict with 'attrs' and 'value' keys.
///
/// Returns:
///     Dict with 'attrs' and 'value' keys
pub fn from_xmlnode(registry: &Registry, element: &Element) -> Result<Value> {
    let node = |attrs: IndexMap<String, Value>, value: Value| {
        let mut result = IndexMap::with_capacity(2);
        result.insert("attrs".to_string(), Value::Dict(attrs));
        result.insert("value".to_string(), value);
        Value::Dict(result)
    };
    let tagged = |tag: &str, data: Value| {
        let mut result = IndexMap::with_capacity(1);
        result.insert(tag.to_string(), data);
        Value::Dict(result)
    };

    // Hydrate attributes
    let mut attrs = IndexMap::with_capacity(element.attrib.len());
    for (attr_name, attr_value) in &element.attrib {
        attrs.insert(
            attr_name.clone(),
            from_tytx(registry, Some(&Encoded::from(attr_value.as_str())), None)?,
        );
    }

    // Process children
    let children = &element.children;

    if !children.is_empty() {
        if children.len() == 1 {
            // Single child: return as dict {tag: {...}}
            let child = &children[0];
            let child_data = from_xmlnode(registry, child)?;
            return Ok(node(attrs, tagged(&child.tag, child_data)));
        } else {
            // Multiple children: return as list [{tag: {...}}, ...]
            let mut value = Vec::with_capacity(children.len());
            for child in children {
                let child_data = from_xmlnode(registry, child)?;
                value.push(tagged(&child.tag, child_data));
            }
            return Ok(node(attrs, Value::List(value)));
        }
    }

    // Leaf node
    let text = Encoded::from(element.text.as_deref().unwrap_or_default());
    Ok(node(attrs, from_tytx(registry, Some(&text), None)?))
}

/// Decode a TYTX XML string to a value.
///
/// If the root element is 'tytx_root', it is automatically unwrapped
/// and the inner value is returned directly.
///
/// Args:
///     data: XML string with typed values
///
/// Returns:
///     If root is 'tytx_root': the unwrapped value (dict, list, or scalar)
///     Otherwise: Dict in format {"tag": {"attrs": {...}, "value": ...}}
pub fn from_xml(registry: &Registry, data: &str) -> Result<Value> {
    let mut root = fromstring(data)?;

    // Unwrap tytx_root: work on the inner content
    if root.tag == "tytx_root" {
        if root.children.is_empty() {
            // empty element -> empty string
            let text = root.text.unwrap_or_default();
            return from_tytx(registry, Some(&Encoded::Str(text)), None);
        }
        root = root.children.swap_remove(0);
    }

    // From here: root is the real node
    let result = from_xmlnode(registry, &root)?;
    let mut tagged = IndexMap::with_capacity(1);
    tagged.insert(root.tag.clone(), result);
    Ok(Value::Dict(tagged))
}
