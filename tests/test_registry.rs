// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Tests for custom type registration hooks (register_type).
//!
//! Translation of tests/test_registry.py. Each test builds its own
//! `Registry`: there is no global registry to snapshot and restore.
//!
//! Not translated, because Rust types have no ancestors:
//! test_subclass_travels_under_parent_suffix, test_builtin_subclass_not_matched,
//! test_subclass_under_parent_code_is_refused,
//! test_unregistered_subclass_uses_parent_code,
//! test_nearest_registered_ancestor_wins.
//! Not translated, because the trait `TytxClass` makes every hook present:
//! test_missing_suffix_raises, test_missing_to_tytx_raises,
//! test_missing_from_tytx_raises.

mod common;

use std::sync::Arc;

use common::{date, dec, dict, list, s, time};
use genro_tytx::{
    from_tytx, get_subtype_dict, register_class, register_subtype, register_type, set_subtype_dict,
    to_tytx, Deserializer, Encoded, Error, Registry, Serializer, Transport, TypeKey, TytxClass,
    Value,
};
use indexmap::IndexMap;

/// A minimal custom type local to the test (no external dependency).
#[derive(Debug, PartialEq)]
struct Point {
    x: i64,
    y: i64,
}

fn point(x: i64, y: i64) -> Value {
    Value::custom(Point { x, y })
}

fn serialize_point() -> Serializer {
    Arc::new(|_r: &Registry, v: &Value| {
        let p = as_custom::<Point>(v);
        Ok(format!("{},{}", p.x, p.y))
    })
}

fn deserialize_point() -> Deserializer {
    Arc::new(|_r: &Registry, text: &str| {
        let (x, y) = text.split_once(',').unwrap();
        Ok(point(x.parse().unwrap(), y.parse().unwrap()))
    })
}

fn as_custom<T: 'static>(v: &Value) -> &T {
    let Value::Custom(_, object) = v else {
        panic!("not a custom value: {v:?}")
    };
    object
        .downcast_ref::<T>()
        .expect("custom value of the expected type")
}

/// Python `==` with `Point.__eq__`: custom values compare by content.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Custom(ka, _), Value::Custom(kb, _)) => {
            if ka != kb {
                return false;
            }
            if a.type_key() == TypeKey::of::<Point>() {
                return as_custom::<Point>(a) == as_custom::<Point>(b);
            }
            if a.type_key() == TypeKey::of::<Branch>() {
                return as_custom::<Branch>(a) == as_custom::<Branch>(b);
            }
            if a.type_key() == TypeKey::of::<SourceBranch>() {
                return as_custom::<SourceBranch>(a) == as_custom::<SourceBranch>(b);
            }
            if a.type_key() == TypeKey::of::<Clockish>() {
                return as_custom::<Clockish>(a) == as_custom::<Clockish>(b);
            }
            false
        }
        (Value::List(a), Value::List(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
        }
        (Value::Dict(a), Value::Dict(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn point_registry() -> Registry {
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        serialize_point(),
        deserialize_point(),
        false,
    )
    .unwrap();
    registry
}

fn encode(registry: &Registry, value: &Value, transport: Option<Transport>) -> Encoded {
    to_tytx(registry, value, transport, false, false, false).unwrap()
}

fn decode(registry: &Registry, data: &Encoded, transport: Option<Transport>) -> Value {
    from_tytx(registry, Some(data), transport).unwrap()
}

// TestRegisterType

#[test]
fn populates_both_registries() {
    let registry = point_registry();
    let (suffix, _, json_native) = &registry.type_registry[&TypeKey::of::<Point>()];
    assert_eq!((suffix.as_str(), *json_native), ("PT", false));
    assert_eq!(registry.suffix_to_type["PT"].0, TypeKey::of::<Point>());
    assert!(registry.custom_types.contains(&TypeKey::of::<Point>()));
}

#[test]
fn unregistered_type_raises() {
    let registry = Registry::default();
    let result = to_tytx(
        &registry,
        &dict(&[("p", point(1, 2))]),
        None,
        false,
        false,
        false,
    );
    assert_eq!(
        result,
        Err(Error::TypeError(
            "Type is not JSON serializable: Point".to_string()
        ))
    );
}

#[test]
fn scalar_roundtrip() {
    let registry = point_registry();
    let encoded = encode(&registry, &point(3, 4), None);
    assert_eq!(encoded, Encoded::from("3,4::PT"));
    assert!(same(&decode(&registry, &encoded, None), &point(3, 4)));
}

#[test]
fn inside_structure_roundtrip() {
    let registry = point_registry();
    let value = list(&[Value::Int(1), point(5, 6), s("k")]);
    let encoded = encode(&registry, &value, None);
    assert_eq!(encoded, Encoded::from(r#"[1,"5,6::PT","k"]::JS"#));
    assert!(same(&decode(&registry, &encoded, None), &value));
}

#[test]
fn inside_dict_roundtrip() {
    let registry = point_registry();
    let value = dict(&[("origin", point(0, 0)), ("name", s("test"))]);
    let encoded = encode(&registry, &value, None);
    assert!(same(&decode(&registry, &encoded, None), &value));
}

#[test]
fn json_native_skips_suffix() {
    // json_native=true: no suffix unless force_suffix is requested. A Rust
    // value of a custom type is never JSON-native, so the encoder refuses it,
    // where Python writes the str subclass as a JSON string.
    struct Tag(String);
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Tag>(),
        "TG",
        Arc::new(|_r: &Registry, v: &Value| Ok(as_custom::<Tag>(v).0.clone())),
        Arc::new(|_r: &Registry, text: &str| Ok(Value::custom(Tag(text.to_string())))),
        true,
    )
    .unwrap();
    let value = Value::custom(Tag("hello".to_string()));
    assert_eq!(
        to_tytx(&registry, &value, None, false, false, false),
        Err(Error::TypeError(
            "Type is not JSON serializable: Tag".to_string()
        ))
    );
    assert_eq!(
        to_tytx(&registry, &value, None, false, false, true).unwrap(),
        Encoded::from("hello::TG")
    );
}

#[test]
fn registry_is_per_instance() {
    let _ = point_registry();
    let registry = Registry::default();
    assert!(!registry.type_registry.contains_key(&TypeKey::of::<Point>()));
    assert!(!registry.suffix_to_type.contains_key("PT"));
}

#[test]
fn suffix_collision_raises() {
    let mut registry = Registry::default();
    let result = register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "N",
        serialize_point(),
        deserialize_point(),
        false,
    );
    assert_eq!(
        result,
        Err(Error::ValueError(
            "TYTX suffix 'N' is already registered for Decimal".to_string()
        ))
    );
}

#[test]
fn custom_suffix_collision_raises() {
    struct Other;
    let mut registry = point_registry();
    let result = register_type(
        &mut registry,
        TypeKey::of::<Other>(),
        "PT",
        Arc::new(|_r: &Registry, _v: &Value| Ok(String::new())),
        Arc::new(|_r: &Registry, _t: &str| Ok(Value::custom(Other))),
        false,
    );
    assert_eq!(
        result,
        Err(Error::ValueError(
            "TYTX suffix 'PT' is already registered for Point".to_string()
        ))
    );
}

#[test]
fn same_class_reregistration_replaces() {
    let mut registry = point_registry();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        Arc::new(|_r: &Registry, v: &Value| {
            let p = as_custom::<Point>(v);
            Ok(format!("{};{}", p.x, p.y))
        }),
        Arc::new(|_r: &Registry, text: &str| {
            let (x, y) = text.split_once(';').unwrap();
            Ok(point(x.parse().unwrap(), y.parse().unwrap()))
        }),
        false,
    )
    .unwrap();
    let encoded = encode(&registry, &point(1, 2), None);
    assert_eq!(encoded, Encoded::from("1;2::PT"));
    assert!(same(&decode(&registry, &encoded, None), &point(1, 2)));
}

// TestRegisterClass

#[derive(Debug, PartialEq)]
struct Vec2 {
    a: i64,
    b: i64,
}

impl TytxClass for Vec2 {
    fn tytx_suffix() -> &'static str {
        "VC"
    }
    fn to_tytx(&self) -> String {
        format!("{}|{}", self.a, self.b)
    }
    fn from_tytx(text: &str) -> genro_tytx::Result<Vec2> {
        let (a, b) = text.split_once('|').unwrap();
        Ok(Vec2 {
            a: a.parse().unwrap(),
            b: b.parse().unwrap(),
        })
    }
}

#[test]
fn register_class_registers() {
    let mut registry = Registry::default();
    register_class::<Vec2>(&mut registry).unwrap();
    assert_eq!(registry.type_registry[&TypeKey::of::<Vec2>()].0, "VC");
    assert_eq!(registry.suffix_to_type["VC"].0, TypeKey::of::<Vec2>());

    let value = list(&[Value::Int(1), Value::custom(Vec2 { a: 3, b: 4 }), s("k")]);
    let encoded = encode(&registry, &value, None);
    assert_eq!(encoded, Encoded::from(r#"[1,"3|4::VC","k"]::JS"#));
    let Value::List(decoded) = decode(&registry, &encoded, None) else {
        unreachable!()
    };
    assert_eq!(as_custom::<Vec2>(&decoded[1]), &Vec2 { a: 3, b: 4 });
}

#[test]
fn from_tytx_is_the_deserializer() {
    let mut registry = Registry::default();
    register_class::<Vec2>(&mut registry).unwrap();
    let (_, deserializer) = &registry.suffix_to_type["VC"];
    let rebuilt = deserializer(&registry, "7|8").unwrap();
    assert_eq!(as_custom::<Vec2>(&rebuilt), &Vec2 { a: 7, b: 8 });
}

#[test]
fn json_native_flag_read_from_class() {
    struct Tag;
    impl TytxClass for Tag {
        fn tytx_suffix() -> &'static str {
            "TG"
        }
        fn to_tytx(&self) -> String {
            String::new()
        }
        fn from_tytx(_text: &str) -> genro_tytx::Result<Tag> {
            Ok(Tag)
        }
        fn tytx_json_native() -> bool {
            true
        }
    }
    let mut registry = Registry::default();
    register_class::<Tag>(&mut registry).unwrap();
    assert!(registry.type_registry[&TypeKey::of::<Tag>()].2);
}

// TestMsgpackCustomTypes

#[test]
fn msgpack_scalar_roundtrip() {
    let registry = point_registry();
    let packed = encode(&registry, &point(3, 4), Some(Transport::Msgpack));
    assert!(matches!(packed, Encoded::Bytes(_)));
    assert!(same(
        &decode(&registry, &packed, Some(Transport::Msgpack)),
        &point(3, 4)
    ));
}

#[test]
fn msgpack_nested_in_dict_and_list() {
    let registry = point_registry();
    let value = dict(&[
        ("origin", point(0, 0)),
        ("path", list(&[point(1, 2), s("k"), Value::Int(5)])),
    ]);
    let packed = encode(&registry, &value, Some(Transport::Msgpack));
    assert!(same(
        &decode(&registry, &packed, Some(Transport::Msgpack)),
        &value
    ));
}

#[test]
fn msgpack_unknown_suffix_degrades_to_string() {
    let mut registry = point_registry();
    let packed = encode(
        &registry,
        &dict(&[("p", point(3, 4))]),
        Some(Transport::Msgpack),
    );
    registry.suffix_to_type.shift_remove("PT"); // a receiver without the registration
    assert_eq!(
        decode(&registry, &packed, Some(Transport::Msgpack)),
        dict(&[("p", s("3,4::PT"))])
    );
}

#[derive(Debug, PartialEq)]
struct Clockish {
    text: String,
}

#[test]
fn msgpack_payload_containing_colons() {
    // The ext payload splits at the FIRST ':' only.
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Clockish>(),
        "CK",
        Arc::new(|_r: &Registry, v: &Value| Ok(as_custom::<Clockish>(v).text.clone())),
        Arc::new(|_r: &Registry, text: &str| {
            Ok(Value::custom(Clockish {
                text: text.to_string(),
            }))
        }),
        false,
    )
    .unwrap();
    let value = dict(&[(
        "t",
        Value::custom(Clockish {
            text: "12:30:45".to_string(),
        }),
    )]);
    let packed = encode(&registry, &value, Some(Transport::Msgpack));
    assert!(same(
        &decode(&registry, &packed, Some(Transport::Msgpack)),
        &value
    ));
}

#[test]
fn msgpack_builtin_ext_types_unchanged() {
    let registry = point_registry();
    let value = dict(&[
        ("price", dec("100.50")),
        ("day", date(2025, 1, 15)),
        ("at", time(10, 30, 0, 0)),
        ("p", point(1, 2)),
    ]);
    let packed = encode(&registry, &value, Some(Transport::Msgpack));
    assert!(same(
        &decode(&registry, &packed, Some(Transport::Msgpack)),
        &value
    ));
}

#[test]
fn msgpack_unregistered_type_still_raises() {
    let registry = Registry::default();
    let result = to_tytx(
        &registry,
        &dict(&[("p", point(1, 2))]),
        Some(Transport::Msgpack),
        false,
        false,
        false,
    );
    assert_eq!(
        result,
        Err(Error::TypeError(
            "Unknown type: <class 'Point'>".to_string()
        ))
    );
}

// TestRegisteredSubclassProtocol, the parts with no subclass

/// A container type owning its wire format, standing in for Bag ("X").
#[derive(Debug, PartialEq, Default)]
struct Branch {
    items: IndexMap<String, String>,
}

fn branch_to_tytx(items: &IndexMap<String, String>) -> String {
    items
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn branch_from_tytx(text: &str) -> IndexMap<String, String> {
    if text.is_empty() {
        return IndexMap::new();
    }
    text.split(',')
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap();
            (k.to_string(), v.to_string())
        })
        .collect()
}

impl TytxClass for Branch {
    fn tytx_suffix() -> &'static str {
        "XB"
    }
    fn to_tytx(&self) -> String {
        branch_to_tytx(&self.items)
    }
    fn from_tytx(text: &str) -> genro_tytx::Result<Branch> {
        Ok(Branch {
            items: branch_from_tytx(text),
        })
    }
}

/// A second class registered with its own code.
#[derive(Debug, PartialEq, Default)]
struct SourceBranch {
    items: IndexMap<String, String>,
}

impl TytxClass for SourceBranch {
    fn tytx_suffix() -> &'static str {
        "XSB"
    }
    fn to_tytx(&self) -> String {
        branch_to_tytx(&self.items)
    }
    fn from_tytx(text: &str) -> genro_tytx::Result<SourceBranch> {
        Ok(SourceBranch {
            items: branch_from_tytx(text),
        })
    }
}

fn branch(pairs: &[(&str, &str)]) -> Value {
    Value::custom(Branch {
        items: pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    })
}

fn source_branch(pairs: &[(&str, &str)]) -> Value {
    Value::custom(SourceBranch {
        items: pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    })
}

fn both_registered() -> Registry {
    let mut registry = Registry::default();
    register_class::<Branch>(&mut registry).unwrap();
    register_class::<SourceBranch>(&mut registry).unwrap();
    registry
}

#[test]
fn each_class_emits_its_own_code() {
    let registry = both_registered();
    let encoded = encode(
        &registry,
        &dict(&[
            ("data", branch(&[("a", "1")])),
            ("source", source_branch(&[("b", "2")])),
        ]),
        None,
    )
    .cast_str();
    assert!(encoded.contains(r#""a=1::XB""#));
    assert!(encoded.contains(r#""b=2::XSB""#));
}

#[test]
fn identity_survives_dict_and_list() {
    let registry = both_registered();
    let value = dict(&[
        ("data", branch(&[("a", "1")])),
        ("source", source_branch(&[("b", "2")])),
        ("mixed", list(&[branch(&[]), source_branch(&[]), s("k")])),
    ]);
    for transport in [None, Some(Transport::Json), Some(Transport::Msgpack)] {
        let decoded = decode(&registry, &encode(&registry, &value, transport), transport);
        assert!(same(&decoded, &value), "{transport:?}");
        let Value::Dict(map) = &decoded else {
            unreachable!()
        };
        assert_eq!(map["data"].type_key(), TypeKey::of::<Branch>());
        assert_eq!(map["source"].type_key(), TypeKey::of::<SourceBranch>());
    }
}

#[test]
fn xml_payload_is_text() {
    let registry = both_registered();
    let xml = Some(Transport::Xml);
    let text = "<b>abc</b> <svg><path/></svg> a < b A & B &amp; &#65; ]]>\r\n";
    for value in [
        branch(&[("text", text)]),
        source_branch(&[("title", text)]),
        s(text),
        dict(&[(
            "rows",
            list(&[list(&[s(text), dict(&[("title", s(text))])])]),
        )]),
    ] {
        let wire = encode(&registry, &value, xml);
        let Encoded::Str(document) = &wire else {
            panic!("XML must be text");
        };
        let root = genro_tytx::xml::fromstring(document).unwrap();
        assert_eq!(root.tag, "tytx_root");
        assert!(root.children.is_empty());
        assert_eq!(root.text, Some(encode(&registry, &value, None).cast_str()));
        assert!(same(&decode(&registry, &wire, xml), &value));
    }
}

#[test]
fn explicit_xml_element_keeps_children_and_attributes() {
    let registry = Registry::default();
    let xml = Some(Transport::Xml);
    let text = s(r#"<b title="A &amp; B">abc</b>"#);
    let child = dict(&[(
        "item",
        dict(&[("attrs", dict(&[("title", text.clone())])), ("value", text)]),
    )]);
    let value = dict(&[(
        "order",
        dict(&[("value", list(std::slice::from_ref(&child)))]),
    )]);
    let wire = encode(&registry, &value, xml);
    let expected = dict(&[("order", dict(&[("attrs", dict(&[])), ("value", child)]))]);
    assert_eq!(decode(&registry, &wire, xml), expected);
}

#[test]
fn identity_survives_xml() {
    let registry = both_registered();
    let value = dict(&[(
        "root",
        dict(&[(
            "value",
            dict(&[
                ("data", branch(&[("a", "1")])),
                ("source", source_branch(&[])),
            ]),
        )]),
    )]);
    let decoded = decode(
        &registry,
        &encode(&registry, &value, Some(Transport::Xml)),
        Some(Transport::Xml),
    );
    let Value::Dict(decoded) = decoded else {
        unreachable!()
    };
    let Value::Dict(root) = &decoded["root"] else {
        unreachable!()
    };
    let Value::Dict(inner) = &root["value"] else {
        unreachable!()
    };
    assert!(same(&inner["data"], &branch(&[("a", "1")])));
    assert!(same(&inner["source"], &source_branch(&[])));
}

#[test]
fn empty_marker_hydrates_through_public_api() {
    let registry = both_registered();
    assert!(same(
        &decode(&registry, &Encoded::from("::XB"), None),
        &branch(&[])
    ));
    assert_eq!(
        decode(&registry, &Encoded::from("::XSB"), None).type_key(),
        TypeKey::of::<SourceBranch>()
    );
    let value = dict(&[(
        "rows",
        list(&[list(&[s(""), s("n"), Value::Null, s("::XSB"), dict(&[])])]),
    )]);
    let decoded = decode(&registry, &encode(&registry, &value, None), None);
    let Value::Dict(map) = decoded else {
        unreachable!()
    };
    let Value::List(rows) = &map["rows"] else {
        unreachable!()
    };
    let Value::List(row) = &rows[0] else {
        unreachable!()
    };
    assert_eq!(row[3].type_key(), TypeKey::of::<SourceBranch>());
}

#[test]
fn unknown_marker_is_returned_untouched() {
    let registry = both_registered();
    assert_eq!(decode(&registry, &Encoded::from("::ZZ"), None), s("::ZZ"));
    assert_eq!(
        decode(&registry, &Encoded::from(r#"{"v": "::ZZ"}::JS"#), None),
        dict(&[("v", s("::ZZ"))])
    );
    let value = dict(&[("v", s("::ZZ"))]);
    let packed = encode(&registry, &value, Some(Transport::Msgpack));
    assert_eq!(decode(&registry, &packed, Some(Transport::Msgpack)), value);
}

#[test]
fn msgpack_does_not_rescan_strings() {
    let registry = both_registered();
    let value = dict(&[("v", s("::XB"))]);
    let packed = encode(&registry, &value, Some(Transport::Msgpack));
    assert_eq!(decode(&registry, &packed, Some(Transport::Msgpack)), value);
    assert!(same(
        &decode(&registry, &Encoded::from(r#"{"v": "::XB"}::JS"#), None),
        &dict(&[("v", branch(&[]))])
    ));
}

// TestSuffixGrammar

#[test]
fn suffix_accepted() {
    for suffix in ["X", "XS", "BAG", "SOURCE"] {
        let mut registry = Registry::default();
        register_type(
            &mut registry,
            TypeKey::of::<Point>(),
            suffix,
            serialize_point(),
            deserialize_point(),
            false,
        )
        .unwrap();
        assert_eq!(registry.suffix_to_type[suffix].0, TypeKey::of::<Point>());
    }
}

#[test]
fn suffix_refused() {
    for suffix in [
        "", "x", "Xs", "X:S", "X::S", "X1", "X S", "::X", "ZZ\n", "\nZZ", "ZZ\r\n",
    ] {
        let mut registry = Registry::default();
        let result = register_type(
            &mut registry,
            TypeKey::of::<Point>(),
            suffix,
            serialize_point(),
            deserialize_point(),
            false,
        );
        let Err(Error::ValueError(message)) = result else {
            panic!("{suffix:?} accepted")
        };
        assert!(message.contains("invalid"), "{message}");
        assert!(!registry.suffix_to_type.contains_key(suffix));
        assert!(!registry.type_registry.contains_key(&TypeKey::of::<Point>()));
    }
    let mut registry = Registry::default();
    assert_eq!(
        register_type(
            &mut registry,
            TypeKey::of::<Point>(),
            "ZZ\n",
            serialize_point(),
            deserialize_point(),
            false
        ),
        Err(Error::ValueError(
            "TYTX suffix 'ZZ\\n' is invalid: expected uppercase ASCII letters only".to_string()
        ))
    );
}

#[test]
fn long_code_round_trips() {
    for suffix in ["SOURCE", "SOURCEBRANCH"] {
        for transport in [
            None,
            Some(Transport::Json),
            Some(Transport::Xml),
            Some(Transport::Msgpack),
        ] {
            let mut registry = Registry::default();
            register_type(
                &mut registry,
                TypeKey::of::<Point>(),
                suffix,
                serialize_point(),
                deserialize_point(),
                false,
            )
            .unwrap();
            let value = dict(&[("root", dict(&[("value", list(&[point(1, 2), s("k")]))]))]);
            let encoded = encode(&registry, &value, transport);
            if let Encoded::Str(text) = &encoded {
                assert!(text.contains(&format!("::{suffix}")));
            }
            let Value::Dict(decoded) = decode(&registry, &encoded, transport) else {
                unreachable!()
            };
            let Value::Dict(root) = &decoded["root"] else {
                unreachable!()
            };
            assert!(same(&root["value"], &list(&[point(1, 2), s("k")])));
        }
    }
}

#[test]
fn register_class_validates_too() {
    struct Bad;
    impl TytxClass for Bad {
        fn tytx_suffix() -> &'static str {
            "bad"
        }
        fn to_tytx(&self) -> String {
            String::new()
        }
        fn from_tytx(_text: &str) -> genro_tytx::Result<Bad> {
            Ok(Bad)
        }
    }
    let mut registry = Registry::default();
    assert!(matches!(
        register_class::<Bad>(&mut registry),
        Err(Error::ValueError(m)) if m.contains("invalid")
    ));
}

// TestSubtypeDict

fn subtypes(items: &[(&str, TypeKey)]) -> IndexMap<String, TypeKey> {
    items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn unset_suffix_returns_empty_dict() {
    let registry = Registry::default();
    assert!(get_subtype_dict(&registry, "ZZ").is_empty());
}

#[test]
fn set_then_get_returns_the_same_dict() {
    let mut registry = Registry::default();
    let dict = subtypes(&[("Branch", TypeKey::of::<Branch>())]);
    set_subtype_dict(&mut registry, "XB", dict.clone());
    assert_eq!(get_subtype_dict(&registry, "XB"), dict);
}

#[test]
fn set_replaces_the_whole_dict() {
    let mut registry = Registry::default();
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("Branch", TypeKey::of::<Branch>())]),
    );
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("SourceBranch", TypeKey::of::<SourceBranch>())]),
    );
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("SourceBranch", TypeKey::of::<SourceBranch>())])
    );
}

#[test]
fn read_add_set() {
    let mut registry = Registry::default();
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("Branch", TypeKey::of::<Branch>())]),
    );
    let mut extended = get_subtype_dict(&registry, "XB");
    extended.insert("SourceBranch".to_string(), TypeKey::of::<SourceBranch>());
    set_subtype_dict(&mut registry, "XB", extended);
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[
            ("Branch", TypeKey::of::<Branch>()),
            ("SourceBranch", TypeKey::of::<SourceBranch>())
        ])
    );
}

#[test]
fn subtype_dicts_are_per_suffix() {
    let mut registry = Registry::default();
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("Branch", TypeKey::of::<Branch>())]),
    );
    assert!(get_subtype_dict(&registry, "XSB").is_empty());
}

#[test]
fn nothing_is_checked() {
    let mut registry = Registry::default();
    set_subtype_dict(
        &mut registry,
        "NOTREGISTERED",
        subtypes(&[("anything", TypeKey::Int)]),
    );
    assert_eq!(
        get_subtype_dict(&registry, "NOTREGISTERED"),
        subtypes(&[("anything", TypeKey::Int)])
    );
}

#[test]
fn subtype_dict_does_not_change_the_wire() {
    let mut registry = Registry::default();
    register_class::<Branch>(&mut registry).unwrap();
    let value = dict(&[("b", branch(&[("a", "1")]))]);
    let before = encode(&registry, &value, None);
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("Branch", TypeKey::of::<Branch>())]),
    );
    assert_eq!(encode(&registry, &value, None), before);
}

// TestRegisterSubtype

#[test]
fn default_name_is_the_class_name() {
    let mut registry = Registry::default();
    register_subtype(&mut registry, "XB", TypeKey::of::<SourceBranch>(), None).unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("SourceBranch", TypeKey::of::<SourceBranch>())])
    );
}

#[test]
fn explicit_name() {
    let mut registry = Registry::default();
    register_subtype(
        &mut registry,
        "XB",
        TypeKey::of::<SourceBranch>(),
        Some("Source"),
    )
    .unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("Source", TypeKey::of::<SourceBranch>())])
    );
}

#[test]
fn keeps_the_existing_entries() {
    let mut registry = Registry::default();
    set_subtype_dict(
        &mut registry,
        "XB",
        subtypes(&[("Branch", TypeKey::of::<Branch>())]),
    );
    register_subtype(&mut registry, "XB", TypeKey::of::<SourceBranch>(), None).unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[
            ("Branch", TypeKey::of::<Branch>()),
            ("SourceBranch", TypeKey::of::<SourceBranch>())
        ])
    );
}

#[test]
fn same_class_same_name_is_accepted() {
    let mut registry = Registry::default();
    register_subtype(&mut registry, "XB", TypeKey::of::<SourceBranch>(), None).unwrap();
    register_subtype(&mut registry, "XB", TypeKey::of::<SourceBranch>(), None).unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("SourceBranch", TypeKey::of::<SourceBranch>())])
    );
}

#[test]
fn name_owned_by_another_class_raises() {
    let mut registry = Registry::default();
    register_subtype(&mut registry, "XB", TypeKey::of::<Branch>(), None).unwrap();
    assert_eq!(
        register_subtype(&mut registry, "XB", TypeKey::of::<Point>(), Some("Branch")),
        Err(Error::ValueError(
            "TYTX subtype name 'Branch' is already registered for suffix 'XB' by Branch"
                .to_string()
        ))
    );
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("Branch", TypeKey::of::<Branch>())])
    );
}

#[test]
fn register_subtype_dicts_are_per_suffix() {
    let mut registry = Registry::default();
    register_subtype(&mut registry, "XB", TypeKey::of::<Branch>(), None).unwrap();
    register_subtype(&mut registry, "XSB", TypeKey::of::<Point>(), Some("Branch")).unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "XB"),
        subtypes(&[("Branch", TypeKey::of::<Branch>())])
    );
    assert_eq!(
        get_subtype_dict(&registry, "XSB"),
        subtypes(&[("Branch", TypeKey::of::<Point>())])
    );
}

#[test]
fn suffix_need_not_be_registered() {
    let mut registry = Registry::default();
    register_subtype(
        &mut registry,
        "NOTREGISTERED",
        TypeKey::of::<Branch>(),
        None,
    )
    .unwrap();
    assert_eq!(
        get_subtype_dict(&registry, "NOTREGISTERED"),
        subtypes(&[("Branch", TypeKey::of::<Branch>())])
    );
}

#[test]
fn serializer_error_goes_up_through_every_transport() {
    // Python: the exception of a serializer goes up through to_tytx.
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        Arc::new(|_r: &Registry, _v: &Value| Err(Error::ValueError("no point".to_string()))),
        deserialize_point(),
        false,
    )
    .unwrap();
    let mut data = IndexMap::new();
    data.insert("p".to_string(), point(1, 2));
    let data = Value::Dict(data);
    let expected = Err(Error::ValueError("no point".to_string()));
    for transport in [
        None,
        Some(Transport::Json),
        Some(Transport::Xml),
        Some(Transport::Msgpack),
    ] {
        assert_eq!(
            to_tytx(&registry, &data, transport, false, false, false),
            expected
        );
    }
    assert_eq!(
        to_tytx(&registry, &data, None, false, true, false),
        expected
    );
}

#[test]
fn serializer_reads_the_registry() {
    // Python: a serializer reads the module-level registry.
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        Arc::new(|r: &Registry, v: &Value| {
            let p = as_custom::<Point>(v);
            Ok(format!("{},{},{}", p.x, p.y, r.custom_types.len()))
        }),
        deserialize_point(),
        false,
    )
    .unwrap();
    assert_eq!(
        to_tytx(&registry, &point(1, 2), None, false, false, false).unwrap(),
        Encoded::from("1,2,1::PT")
    );
}
