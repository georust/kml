use kml::types::Element;
use kml::{Kml, KmlWriter};

fn pretty(kml: &Kml) -> String {
    let mut bytes = Vec::new();
    KmlWriter::new(quick_xml::Writer::new_with_indent(&mut bytes, b' ', 2))
        .write(kml)
        .unwrap();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn text_after_a_child_stays_after_that_child() {
    let xml = r#"<Placemark xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor"><v:box>before<v:child/>after</v:box></Placemark>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected Placemark")
    };
    let [extension] = &placemark.children[..] else {
        panic!("Expected an extension")
    };
    assert_eq!(extension.content.as_deref(), Some("before"));
    let [child, tail] = &extension.children[..] else {
        panic!("Expected child and tail")
    };
    assert_eq!(child.name, "v:child");
    assert_eq!(tail.name, "#text");
    assert_eq!(tail.content.as_deref(), Some("after"));
    for output in [kml.to_string(), pretty(&kml)] {
        assert!(
            output.contains("<v:box>before<v:child></v:child>after</v:box>"),
            "{output}"
        );
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn nested_mixed_content_combines_text_fragments_without_raw_xml() {
    let xml = r#"<v:box xmlns:v="urn:vendor"><v:a/> &amp; <!--x--><?pi?>after <![CDATA[<b>]]><v:b>one<v:c/>two</v:b><v:d/> tail&#33;</v:box>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Element(root) = &kml else {
        panic!("Expected Element")
    };
    assert_eq!(root.name, "v:box");
    assert_eq!(root.content, None);
    let [a, text, b, d, tail] = &root.children[..] else {
        panic!("Expected ordered children")
    };
    assert_eq!(a.name, "v:a");
    assert_eq!(text.content.as_deref(), Some(" & after <b>"));
    assert_eq!(b.content.as_deref(), Some("one"));
    assert_eq!(b.children[1].content.as_deref(), Some("two"));
    assert_eq!(d.name, "v:d");
    assert_eq!(tail.content.as_deref(), Some(" tail!"));
    for output in [kml.to_string(), pretty(&kml)] {
        assert!(
            output.contains(
                "<v:a></v:a> &amp; after &lt;b&gt;<v:b>one<v:c></v:c>two</v:b><v:d></v:d> tail!"
            ),
            "{output}"
        );
        assert!(!output.contains("#text"));
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn indentation_is_not_mixed_text_but_inline_spaces_are_significant() {
    let xml = "<box>\n  <a>one</a>\n  <b>two</b>\n</box>";
    let kml: Kml = xml.parse().unwrap();
    let Kml::Element(root) = &kml else {
        panic!("Expected Element")
    };
    assert_eq!(root.content, None);
    assert_eq!(root.children.len(), 2);
    let inline: Kml = "<box><a/> <b/> </box>".parse().unwrap();
    assert_eq!(inline.to_string(), "<box><a></a> <b></b> </box>");
    assert_eq!(pretty(&inline), inline.to_string());
}

#[test]
fn xml_space_is_inherited_and_can_be_reset() {
    let xml = "<Placemark xmlns:v=\"urn:vendor\" xml:space=\"preserve\"><v:box>\n <v:child>\n</v:child>\n <v:default xml:space=\"default\">\n  <v:empty/>\n</v:default>\n</v:box></Placemark>";
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(p) = &kml else {
        panic!("Expected Placemark")
    };
    let root = &p.children[0];
    assert_eq!(root.content.as_deref(), Some("\n "));
    let [child, gap, reset, tail] = &root.children[..] else {
        panic!("Expected preserved whitespace")
    };
    assert_eq!(child.content.as_deref(), Some("\n"));
    assert_eq!(gap.content.as_deref(), Some("\n "));
    assert_eq!(reset.content, None);
    assert_eq!(reset.children.len(), 1);
    assert_eq!(tail.content.as_deref(), Some("\n"));
    for output in [kml.to_string(), pretty(&kml)] {
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn existing_element_literals_still_write_leading_text() {
    let kml: Kml = Kml::Element(Element {
        name: "box".into(),
        attrs: Default::default(),
        content: Some("leading".into()),
        children: vec![Element {
            name: "child".into(),
            ..Default::default()
        }],
    });
    assert_eq!(kml.to_string(), "<box>leading<child></child></box>");
    assert_eq!(pretty(&kml), kml.to_string());
}

#[test]
fn folder_keeps_mixed_extensions_separate_from_its_metadata() {
    let xml = r#"<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:demo">
        <Document><Folder>
            <name>Folder name</name>
            <v:item>左<v:b/>中<v:span>a&amp;b<![CDATA[ > ]]><v:i/> c</v:span>右</v:item>
            <v:name>vendor</v:name>
            <v:Link>one<v:x/>two</v:Link>
        </Folder></Document>
    </kml>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::KmlDocument(root) = &kml else {
        panic!("Expected kml")
    };
    let Kml::Document { elements, .. } = &root.elements[0] else {
        panic!("Expected Document")
    };
    let Kml::Folder(folder) = &elements[0] else {
        panic!("Expected Folder")
    };
    assert_eq!(folder.name.as_deref(), Some("Folder name"));
    let [Kml::Element(item), Kml::Element(name), Kml::Element(link)] = &folder.elements[..] else {
        panic!("Expected three extensions")
    };
    assert_eq!(item.name, "v:item");
    assert_eq!(item.content.as_deref(), Some("左"));
    assert_eq!(item.children[1], Element::text("中"));
    assert_eq!(item.children[2].content.as_deref(), Some("a&b > "));
    assert_eq!(item.children[2].children[1], Element::text(" c"));
    assert_eq!(item.children[3], Element::text("右"));
    assert_eq!(name.name, "v:name");
    assert_eq!(link.name, "v:Link");
    for output in [kml.to_string(), pretty(&kml)] {
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn text_nodes_escape_markup_and_preserve_carriage_returns() {
    let child = Element {
        name: "child".into(),
        ..Default::default()
    };
    let text = Element::text("\r<&>\r\n😀");
    assert!(text.is_text());
    assert!(!child.is_text());
    let kml: Kml = Kml::Element(Element {
        name: "box".into(),
        children: vec![child, text],
        ..Default::default()
    });
    for output in [kml.to_string(), pretty(&kml)] {
        assert_eq!(
            output,
            "<box><child></child>&#13;&lt;&amp;&gt;&#13;\n😀</box>"
        );
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
    let input: Kml = "<box>abc\r\n<child/>x&#13;y</box>".parse().unwrap();
    assert_eq!(input.to_string(), "<box>abc\n<child></child>x&#13;y</box>");
}

#[test]
fn inline_space_survives_an_indented_tail() {
    let xml = "<v:box xmlns:v=\"urn:vendor\"><v:a/> <v:b/>\n</v:box>";
    let kml: Kml = xml.parse().unwrap();
    let Kml::Element(root) = &kml else {
        panic!("Expected Element")
    };
    let [a, space, b, tail] = &root.children[..] else {
        panic!("Expected both whitespace runs")
    };
    assert_eq!((a.name.as_str(), b.name.as_str()), ("v:a", "v:b"));
    assert_eq!(space, &Element::text(" "));
    assert_eq!(tail, &Element::text("\n"));
    for output in [kml.to_string(), pretty(&kml)] {
        assert!(output.contains("</v:a> <v:b></v:b>\n</v:box>"));
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
    let leaf: Kml = "<box>\n</box>".parse().unwrap();
    assert_eq!(leaf.to_string(), "<box>\n</box>");
}

#[test]
fn folder_metadata_uses_the_resolved_namespace() {
    for ns in ["", "urn:vendor"] {
        let xml = format!(
            r#"<Folder xmlns="http://www.opengis.net/kml/2.2">
            <name>K</name><name xmlns="{ns}">V</name>
            <description>KML</description><description xmlns="{ns}">vendor</description>
            <styleUrl>#k</styleUrl><styleUrl xmlns="{ns}">#other</styleUrl>
        </Folder>"#
        );
        let kml: Kml = xml.parse().unwrap();
        let Kml::Folder(folder) = &kml else {
            panic!("Expected Folder")
        };
        assert_eq!(folder.name.as_deref(), Some("K"));
        assert_eq!(folder.description.as_deref(), Some("KML"));
        assert_eq!(folder.style_url.as_deref(), Some("#k"));
        assert_eq!(folder.elements.len(), 3);
        let Kml::Element(ext) = &folder.elements[0] else {
            panic!("Expected extension")
        };
        assert_eq!(ext.attrs["xmlns"], ns);
        assert_eq!(ext.content.as_deref(), Some("V"));
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn prefixed_kml_keeps_the_original_default_namespace_inside_extensions() {
    use quick_xml::events::Event;
    use quick_xml::name::{Namespace, ResolveResult};
    for default in [
        "",
        "urn:local",
        "http://earth.google.com/kml/2.1",
        "http://www.opengis.net/kml/2.3",
    ] {
        let binding = if default.is_empty() {
            String::new()
        } else {
            format!(r#" xmlns="{default}""#)
        };
        let xml = format!(
            r#"<k:kml xmlns:k="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor"{binding}>
                <k:Document><k:Placemark>
                    <v:box v:attr="a&#9;b&#10;c&#13;d&amp;#13;">one<plain/>two<v:tag>three<inner/>four</v:tag>end</v:box>
                    <Model/><name>other</name><k:name>native</k:name>
                </k:Placemark></k:Document>
            </k:kml>"#
        );
        let kml: Kml = xml.parse().unwrap();
        for output in [kml.to_string(), pretty(&kml)] {
            assert_eq!(output.parse::<Kml>().unwrap(), kml);
            assert!(output.contains(r#"v:attr="a&#9;b&#10;c&#13;d&amp;#13;""#));
            let mut reader = quick_xml::NsReader::from_str(&output);
            let mut names = Vec::new();
            loop {
                let (namespace, event) = reader.read_resolved_event().unwrap();
                match event {
                    Event::Start(e) | Event::Empty(e)
                        if matches!(
                            e.local_name().as_ref(),
                            b"plain" | b"inner" | b"Model" | b"name"
                        ) =>
                    {
                        let local = e.local_name();
                        if local.as_ref() == b"name"
                            && namespace
                                == ResolveResult::Bound(Namespace(
                                    b"http://www.opengis.net/kml/2.2",
                                ))
                        {
                            continue;
                        }
                        let expected = if binding.is_empty() {
                            ResolveResult::Unbound
                        } else {
                            ResolveResult::Bound(Namespace(default.as_bytes()))
                        };
                        assert_eq!(namespace, expected, "{output}");
                        names.push(local.as_ref().to_vec());
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            assert_eq!(names, [b"plain".as_slice(), b"inner", b"Model", b"name"]);
        }
    }
}

#[test]
fn explicit_line_breaks_survive_two_extension_roundtrips() {
    for (gap, expected) in [
        ("&#10;", "\n"),
        ("&#xA;", "\n"),
        ("<![CDATA[\n]]>", "\n"),
        (" &#10; ", " \n "),
        ("\t<![CDATA[\n]]> ", "\t\n "),
        ("&#13;", "\r"),
        ("x&#10;", "x\n"),
    ] {
        for (parent, wrapper) in [
            ("", ""),
            (" xml:space=\"preserve\"", ""),
            ("", " xml:space=\"preserve\""),
            (" xml:space=\"preserve\"", " xml:space=\"default\""),
        ] {
            let xml = format!(
                r#"<Placemark xmlns="http://www.opengis.net/kml/2.2"{parent}><x:w xmlns:x="urn:x"{wrapper}><x:a>A</x:a>{gap}<x:b>B</x:b></x:w></Placemark>"#
            );
            let kml: Kml = xml.parse().unwrap();
            let Kml::Placemark(p) = &kml else {
                panic!("Expected Placemark")
            };
            let [a, text, b] = &p.children[0].children[..] else {
                panic!("Expected a text run between the two children in {xml}")
            };
            assert_eq!((a.name.as_str(), b.name.as_str()), ("x:a", "x:b"));
            assert_eq!(text, &Element::text(expected));
            for write in [Kml::to_string, pretty] {
                let first: Kml = write(&kml).parse().unwrap();
                assert_eq!(first, kml, "{xml}");
                assert_eq!(write(&first).parse::<Kml>().unwrap(), kml, "{xml}");
            }
        }
    }

    let kml: Kml = "<box>&#10;<a/>\n<b/><![CDATA[\n]]></box>".parse().unwrap();
    let Kml::Element(e) = &kml else {
        panic!("Expected extension")
    };
    assert_eq!(e.content.as_deref(), Some("\n"));
    assert_eq!(e.children[1], Element::text("\n"));
    assert_eq!(e.children[3], Element::text("\n"));
    assert_eq!(pretty(&kml).parse::<Kml>().unwrap(), kml);
}

#[test]
fn empty_text_does_not_hide_significant_line_breaks() {
    let expected: Kml = "<box><a/>&#10;<b/></box>".parse().unwrap();
    let Kml::Element(root) = &expected else {
        panic!("Expected extension")
    };
    let mut leading = root.clone();
    leading.content = Some(String::new());
    let mut inline = root.clone();
    inline.children.insert(1, Element::text(""));
    for kml in [Kml::Element(leading), Kml::Element(inline)] {
        for write in [Kml::to_string, pretty] {
            let output = write(&kml);
            let reread: Kml = output.parse().unwrap();
            assert_eq!(reread, expected, "{output}");
            assert_eq!(write(&reread).parse::<Kml>().unwrap(), expected);
        }
    }
}
