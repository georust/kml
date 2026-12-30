use kml::types::{
    AltitudeMode, Geometry, Link, Location, Model, Orientation, Point, RefreshMode, Scale,
    SeaFloorAltitudeMode, ViewRefreshMode,
};
use kml::{Error, Kml};

#[test]
fn roundtrip_model() {
    let xml = r#"<Model id="building">
        <altitudeMode>relativeToGround</altitudeMode>
        <seaFloorAltitudeMode>relativeToSeaFloor</seaFloorAltitudeMode>
        <Location id="origin">
            <longitude>-112.5</longitude><latitude>35</latitude><altitude>9</altitude>
        </Location>
        <Orientation><heading>30</heading><tilt>10</tilt><roll>-5</roll></Orientation>
        <Scale><x>2</x><z>3</z></Scale>
        <Link id="object"><href>mesh.dae?a=1&amp;b=2</href><refreshInterval>12</refreshInterval></Link>
        <ResourceMap id="textures">
            <Alias id="a"><targetHref>img/a.png</targetHref><sourceHref>a.png</sourceHref></Alias>
            <Alias><targetHref>img/b.png</targetHref><sourceHref>b.png</sourceHref></Alias>
        </ResourceMap>
    </Model>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Model(model) = &kml else {
        panic!("Expected a typed Model")
    };
    assert_eq!(model.attrs["id"], "building");
    assert_eq!(model.altitude_mode, AltitudeMode::RelativeToGround);
    assert_eq!(
        model.sea_floor_altitude_mode,
        Some(SeaFloorAltitudeMode::RelativeToSeaFloor)
    );
    assert_eq!(model.location.attrs["id"], "origin");
    assert_eq!(model.location.longitude, -112.5);
    assert_eq!(model.location.latitude, 35.);
    assert_eq!(model.location.altitude, 9.);
    assert_eq!(model.orientation, Some(Orientation::new(-5., 10., 30.)));
    assert_eq!(model.scale, Some(Scale::new(2., 1., 3.)));
    assert_eq!(model.link.attrs["id"], "object");
    assert_eq!(model.link.href.as_deref(), Some("mesh.dae?a=1&b=2"));
    assert_eq!(model.link.refresh_interval, 12.);
    let resources = model.resource_map.as_ref().unwrap();
    assert_eq!(resources.attrs["id"], "textures");
    assert_eq!(resources.aliases.len(), 2);
    assert_eq!(resources.aliases[0].attrs["id"], "a");
    assert_eq!(resources.aliases[1].source_href.as_deref(), Some("b.png"));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn minimal_model_in_placemark() {
    let xml = r#"<Placemark xmlns:kml="http://www.opengis.net/kml/2.2">
        <kml:Model>
            <kml:Location><kml:longitude>3</kml:longitude></kml:Location>
            <kml:Link><kml:href>house.dae</kml:href></kml:Link>
        </kml:Model>
        <description>House</description>
    </Placemark>"#;
    let kml: Kml<f32> = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected a Placemark")
    };
    let mut model = Model::new(
        Location::new(0., 3., 0.),
        Link {
            href: Some("house.dae".into()),
            ..Default::default()
        },
    );
    model
        .attrs
        .insert("xmlns".into(), "http://www.opengis.net/kml/2.2".into());
    assert_eq!(placemark.geometry, Some(Geometry::Model(Box::new(model))));
    assert!(placemark.children.is_empty());
    assert_eq!(placemark.description.as_deref(), Some("House"));
    assert_eq!(kml.to_string().parse::<Kml<f32>>().unwrap(), kml);
}

#[test]
fn model_in_multi_geometry() {
    let xml = r#"<MultiGeometry>
        <Model>
            <Location/><Orientation/><Scale/>
            <Link><href>object.dae</href></Link><ResourceMap/>
            <extension><Link><href>ignored</href></Link></extension>
        </Model>
        <Point><coordinates>10,5</coordinates></Point>
    </MultiGeometry>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::MultiGeometry(multi) = &kml else {
        panic!("Expected a MultiGeometry")
    };
    let [Geometry::Model(model), Geometry::Point(_)] = &multi.geometries[..] else {
        panic!("Expected a Model followed by a Point")
    };
    assert_eq!(model.link.href.as_deref(), Some("object.dae"));
    assert_eq!(model.orientation, Some(Orientation::default()));
    assert_eq!(model.scale, Some(Scale::default()));
    assert_eq!(model.resource_map, Some(Default::default()));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn invalid_model() {
    for xml in [
        "<Model/>",
        "<Placemark><Model/></Placemark>",
        "<MultiGeometry><Model/></MultiGeometry>",
        "<Model><Location/></Model>",
        "<Model><Link/></Model>",
    ] {
        assert!(matches!(xml.parse::<Kml>(), Err(Error::InvalidGeometry(_))));
    }
    for mode in ["altitudeMode", "seaFloorAltitudeMode"] {
        let xml = format!("<Model><{mode}>invalid</{mode}><Location/><Link/></Model>");
        assert!(matches!(
            xml.parse::<Kml>(),
            Err(Error::InvalidAltitudeMode(_))
        ));
    }
    assert!(matches!(
        "<Model><Location><latitude>x</latitude></Location><Link/></Model>".parse::<Kml>(),
        Err(Error::NumParse(_))
    ));
    assert!("<Model><Location/><Link/>".parse::<Kml>().is_err());
}

#[test]
fn comments_and_processing_instructions_do_not_truncate_model_fields() {
    let xml = r#"<Model xmlns="http://www.opengis.net/kml/2.2">
        <Location/>
        <Link><href>m.<?pi?>dae</href><?pi?><refreshInterval>5</refreshInterval></Link>
        <ResourceMap>
            <Alias><targetHref>a<!--x-->b</targetHref><?pi?><sourceHref>one.png</sourceHref></Alias>
            <?pi?>
            <Alias><targetHref>c</targetHref><sourceHref>two.png</sourceHref></Alias>
        </ResourceMap>
    </Model>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Model(model) = &kml else {
        panic!("Expected Model")
    };
    assert_eq!(model.link.href.as_deref(), Some("m.dae"));
    assert_eq!(model.link.refresh_interval, 5.);
    let aliases = &model.resource_map.as_ref().unwrap().aliases;
    assert_eq!(aliases.len(), 2);
    assert_eq!(aliases[0].target_href.as_deref(), Some("ab"));
    assert_eq!(aliases[0].source_href.as_deref(), Some("one.png"));
    assert_eq!(aliases[1].target_href.as_deref(), Some("c"));
    assert_eq!(aliases[1].source_href.as_deref(), Some("two.png"));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn model_scalar_whitespace_and_empty_defaults() {
    let xml = r#"<Model>
        <altitudeMode/>
        <Location><longitude> 12.5 </longitude><?pi?><latitude>1</latitude><altitude/></Location>
        <Orientation><heading/><?pi?><tilt> 10 </tilt><roll></roll></Orientation>
        <Scale><x/><?pi?><y> 2<!--comment-->.5 </y><z/></Scale>
        <Link>
            <href>a b&amp;c</href>
            <refreshMode/><refreshInterval/><viewRefreshMode/>
            <viewRefreshTime></viewRefreshTime><viewBoundScale/>
        </Link>
    </Model>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Model(model) = &kml else {
        panic!("Expected Model")
    };
    assert_eq!(model.altitude_mode, AltitudeMode::ClampToGround);
    assert_eq!(model.location, Location::new(1., 12.5, 0.));
    assert_eq!(model.orientation, Some(Orientation::new(0., 10., 0.)));
    assert_eq!(model.scale, Some(Scale::new(1., 2.5, 1.)));
    assert_eq!(model.link.href.as_deref(), Some("a b&c"));
    assert_eq!(model.link.refresh_mode, Some(RefreshMode::OnChange));
    assert_eq!(model.link.view_refresh_mode, Some(ViewRefreshMode::Never));
    assert_eq!(model.link.refresh_interval, 4.);
    assert_eq!(model.link.view_refresh_time, 4.);
    assert_eq!(model.link.view_bound_scale, 1.);
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn foreign_names_do_not_override_kml_children() {
    let xml = r#"<Placemark xmlns:k="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor">
        <k:Model>
            <k:altitudeMode>absolute</k:altitudeMode>
            <v:altitudeMode>unknown</v:altitudeMode>
            <k:Location><k:latitude>10</k:latitude><v:latitude>99</v:latitude></k:Location>
            <k:Link>
                <k:href>base.dae</k:href>
                <v:href>vendor.dae</v:href>
                <wrapper><href>nested.dae</href></wrapper>
            </k:Link>
            <v:Link><k:href>custom.dae</k:href></v:Link>
            <Link xmlns="urn:vendor"><href>other.dae</href></Link>
            <k:ResourceMap>
                <v:Alias/>
                <k:Alias><k:targetHref>img.png</k:targetHref><v:targetHref>bad.png</v:targetHref></k:Alias>
            </k:ResourceMap>
        </k:Model>
        <v:Model><v:Location/><v:Link/></v:Model>
    </Placemark>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected Placemark")
    };
    let Some(Geometry::Model(model)) = &placemark.geometry else {
        panic!("Expected Model")
    };
    assert_eq!(model.altitude_mode, AltitudeMode::Absolute);
    assert_eq!(model.location.latitude, 10.);
    assert_eq!(model.link.href.as_deref(), Some("base.dae"));
    let aliases = &model.resource_map.as_ref().unwrap().aliases;
    assert_eq!(aliases.len(), 1);
    assert_eq!(aliases[0].target_href.as_deref(), Some("img.png"));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);

    let only_foreign = r#"<Model><Location/><x:Link xmlns:x="urn:vendor"/></Model>"#;
    assert!(matches!(
        only_foreign.parse::<Kml>(),
        Err(Error::InvalidGeometry(_))
    ));
}

#[test]
fn model_child_errors_are_propagated() {
    for content in ["a&unknown;b", "<nested/>", "xyz</sourceHref>"] {
        let xml = format!(
            "<Model><Location/><Link/><ResourceMap><Alias><targetHref>{content}</targetHref></Alias></ResourceMap></Model>"
        );
        assert!(
            matches!(
                xml.parse::<Kml>(),
                Err(Error::InvalidXmlEvent(_) | Error::MalformedXml(_))
            ),
            "{xml}"
        );
    }
    for xml in [
        "<Model><Location/><Link/><ResourceMap><Alias>",
        "<Model><Location/><Link><href>file.dae</href>",
        "<Model><Location/><Link/><Scale><x>1</x>",
    ] {
        assert!(xml.parse::<Kml>().is_err(), "{xml}");
    }
    let xml = "<Model><Location/><Link><refreshInterval> 1x </refreshInterval></Link></Model>";
    assert!(matches!(xml.parse::<Kml>(), Err(Error::NumParse(_))));
}

#[test]
fn multi_geometry_keeps_points_on_both_sides_of_extensions() {
    for extension in [
        "<v:Model/>",
        "<v:Model></v:Model>",
        "<v:other/>",
        "<v:other></v:other>",
        "<v:Point><coordinates>8,9</coordinates></v:Point>",
    ] {
        let xml = format!(
            r#"<Placemark xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor">
            <MultiGeometry>
                <Point><coordinates>3,4</coordinates></Point>
                {extension}
                <Point><coordinates>1,2</coordinates></Point>
            </MultiGeometry>
        </Placemark>"#
        );
        let kml: Kml = xml.parse().unwrap();
        let Kml::Placemark(placemark) = &kml else {
            panic!("Expected Placemark")
        };
        let Some(Geometry::MultiGeometry(multi)) = &placemark.geometry else {
            panic!("Expected a MultiGeometry for {extension}")
        };
        assert_eq!(
            multi.geometries,
            [
                Geometry::Point(Point::new(3., 4., None)),
                Geometry::Point(Point::new(1., 2., None)),
            ],
            "{extension}"
        );
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn multi_geometry_only_reads_direct_geometry_children() {
    let xml = r#"<MultiGeometry xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor">
        <v:wrapper><Model><Location/><Link><href>nested.dae</href></Link></Model></v:wrapper>
        <unknown><Point><coordinates>7,8</coordinates></Point></unknown>
        <MultiGeometry>
            <v:Model/>
            <Point><coordinates>1,2</coordinates></Point>
        </MultiGeometry>
        <Model><Location/><Link><href>direct.dae</href></Link></Model>
    </MultiGeometry>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::MultiGeometry(multi) = &kml else {
        panic!("Expected MultiGeometry")
    };
    let [Geometry::MultiGeometry(nested), Geometry::Model(model)] = &multi.geometries[..] else {
        panic!("Expected exactly one nested MultiGeometry and one direct Model")
    };
    assert_eq!(
        nested.geometries,
        [Geometry::Point(Point::new(1., 2., None))]
    );
    assert_eq!(model.link.href.as_deref(), Some("direct.dae"));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn model_namespace_resets_cannot_replace_kml_fields() {
    for xml in [
        r#"<Model xmlns="http://www.opengis.net/kml/2.2">
            <Location/><Link><href>k.dae</href></Link>
            <Link xmlns=""><href>v.dae</href></Link>
        </Model>"#,
        r#"<k:Model xmlns:k="http://www.opengis.net/kml/2.2">
            <k:Location/><k:Link><k:href>k.dae</k:href><href>v.dae</href></k:Link>
        </k:Model>"#,
        r#"<Model><Location/><Link><href>k.dae</href></Link></Model>"#,
    ] {
        let kml: Kml = xml.parse().unwrap();
        let Kml::Model(model) = &kml else {
            panic!("Expected Model")
        };
        assert_eq!(model.link.href.as_deref(), Some("k.dae"), "{xml}");
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    }
    let xml =
        r#"<Model xmlns="http://www.opengis.net/kml/2.2"><Location/><Link xmlns=""/></Model>"#;
    assert!(matches!(xml.parse::<Kml>(), Err(Error::InvalidGeometry(_))));
}

#[test]
fn multi_geometry_rejects_invalid_native_models() {
    for model in ["<Model/>", "<Model></Model>", "<Model><Location/></Model>"] {
        let xml = format!(
            r#"<MultiGeometry xmlns="http://www.opengis.net/kml/2.2">{model}</MultiGeometry>"#
        );
        assert!(
            matches!(xml.parse::<Kml>(), Err(Error::InvalidGeometry(_))),
            "{model}"
        );
    }
}

#[test]
fn placemark_preserves_foreign_wrapper_around_model() {
    let xml = r#"<Placemark xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor">
        <v:wrapper><Model><Location/><Link><href>nested.dae</href></Link></Model></v:wrapper>
    </Placemark>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected Placemark")
    };
    assert!(placemark.geometry.is_none());
    let [wrapper] = &placemark.children[..] else {
        panic!("Expected one wrapper")
    };
    assert_eq!(wrapper.name, "v:wrapper");
    let [model] = &wrapper.children[..] else {
        panic!("Expected one wrapped Model")
    };
    assert_eq!(model.name, "Model");
    let [location, link] = &model.children[..] else {
        panic!("Expected Location and Link")
    };
    assert_eq!(location.name, "Location");
    assert!(location.children.is_empty());
    assert_eq!(link.name, "Link");
    assert_eq!(link.children[0].content.as_deref(), Some("nested.dae"));
    let output = kml.to_string();
    assert!(output.contains("<v:wrapper>"));
    assert_eq!(output.parse::<Kml>().unwrap(), kml);
}

#[test]
fn placemark_extension_preserves_empty_attributes_and_cdata() {
    let xml = r#"<Placemark xmlns:v="urn:vendor">
        <v:wrapper><Model><Location id="origin"/><Link><href><![CDATA[a&b.dae]]></href></Link></Model></v:wrapper>
        <v:marker id="marker"/>
    </Placemark>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected Placemark")
    };
    assert!(placemark.geometry.is_none());
    let [wrapper, marker] = &placemark.children[..] else {
        panic!("Expected both extensions")
    };
    assert_eq!(marker.name, "v:marker");
    assert_eq!(marker.attrs["id"], "marker");
    let model = &wrapper.children[0];
    assert_eq!(model.children[0].attrs["id"], "origin");
    assert_eq!(
        model.children[1].children[0].content.as_deref(),
        Some("a&b.dae")
    );
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    assert!(r#"<Placemark xmlns:v="urn:vendor"><v:wrapper><Model>"#
        .parse::<Kml>()
        .is_err());
}

#[test]
fn prefixed_model_documents_keep_the_kml_namespace() {
    let placemark = "<k:Placemark><k:Model><k:Location/><k:Link><k:href>ok.dae</k:href></k:Link></k:Model></k:Placemark>";
    let ns = "http://www.opengis.net/kml/2.2";
    for xml in [
        placemark.replacen(
            "<k:Placemark>",
            &format!(r#"<k:Placemark xmlns:k="{ns}">"#),
            1,
        ),
        format!(r#"<k:kml xmlns:k="{ns}">{placemark}</k:kml>"#),
    ] {
        let kml: Kml = xml.parse().unwrap();
        let item = match &kml {
            Kml::KmlDocument(document) => {
                assert_eq!(document.version, kml::KmlVersion::V22);
                assert_eq!(document.elements.len(), 1);
                &document.elements[0]
            }
            _ => &kml,
        };
        let Kml::Placemark(placemark) = item else {
            panic!("Expected Placemark")
        };
        let Some(Geometry::Model(model)) = &placemark.geometry else {
            panic!("Expected Model")
        };
        assert_eq!(model.link.href.as_deref(), Some("ok.dae"));
        let output = kml.to_string();
        let mut reader = quick_xml::NsReader::from_str(&output);
        loop {
            let (namespace, event) = reader.read_resolved_event().unwrap();
            match event {
                quick_xml::events::Event::Start(_) => assert_eq!(
                    namespace,
                    quick_xml::name::ResolveResult::Bound(quick_xml::name::Namespace(
                        ns.as_bytes()
                    ))
                ),
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn extension_attributes_are_decoded_exactly_once() {
    let xml = r#"<Placemark xmlns="http://www.opengis.net/kml/2.2" xmlns:v="urn:vendor">
        <v:box v:attr="a &amp; b"><Model><Location id="x&#49;"/><Link><href>a.dae</href></Link></Model></v:box>
        <v:marker v:attr="&quot;&lt;&#x26;&gt;&apos;"/>
    </Placemark>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(placemark) = &kml else {
        panic!("Expected Placemark")
    };
    let [wrapper, marker] = &placemark.children[..] else {
        panic!("Expected two extensions")
    };
    assert_eq!(wrapper.attrs["v:attr"], "a & b");
    assert_eq!(wrapper.children[0].children[0].attrs["id"], "x1");
    assert_eq!(marker.attrs["v:attr"], "\"<&>'");
    let output = kml.to_string();
    assert!(output.contains(r#"v:attr="a &amp; b""#));
    assert_eq!(output.parse::<Kml>().unwrap(), kml);
}

#[test]
fn reset_model_namespace_does_not_replace_container_geometry() {
    for model in [
        r#"<Model xmlns=""/>"#,
        r#"<Model xmlns=""><Location/><Link><href>vendor</href></Link></Model>"#,
    ] {
        for container in ["Placemark", "MultiGeometry"] {
            let xml = format!(
                r#"<{container} xmlns="http://www.opengis.net/kml/2.2">
                <Point><coordinates>3,4</coordinates></Point>{model}
            </{container}>"#
            );
            let kml: Kml = xml.parse().unwrap();
            let point = Geometry::Point(Point::new(3., 4., None));
            match &kml {
                Kml::Placemark(placemark) => {
                    assert_eq!(placemark.geometry.as_ref(), Some(&point));
                    assert_eq!(placemark.children.len(), 1);
                    assert_eq!(placemark.children[0].attrs["xmlns"], "");
                }
                Kml::MultiGeometry(multi) => assert_eq!(multi.geometries, [point]),
                _ => panic!("Unexpected container"),
            }
            assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
        }
    }
    let plain = r#"<MultiGeometry><Model xmlns=""/><Point><coordinates>1,2</coordinates></Point></MultiGeometry>"#;
    assert!(matches!(
        plain.parse::<Kml>(),
        Err(Error::InvalidGeometry(_))
    ));
}

#[test]
fn prefixed_model_components_use_their_own_namespace_on_write() {
    use quick_xml::events::Event;
    use quick_xml::name::{Namespace, ResolveResult};
    let kml_ns = "http://www.opengis.net/kml/2.2";
    for default in ["urn:vendor", ""] {
        let xml = format!(
            r#"<k:kml xmlns:k="http://www.opengis.net/kml/2.&#50;" xmlns="{default}">
                <k:Placemark><k:MultiGeometry xmlns="{default}"><k:Model xmlns="{default}">
                    <k:Location xmlns="{default}">
                        <k:longitude>22</k:longitude>
                        <k:longitude xmlns:k="urn:other">88</k:longitude>
                    </k:Location>
                    <k:Orientation xmlns="{default}"><k:tilt>12</k:tilt></k:Orientation>
                    <k:Scale xmlns="{default}"><k:z>3</k:z></k:Scale>
                    <k:Link xmlns="{default}"><k:href>mesh.dae</k:href><href>other</href></k:Link>
                    <k:ResourceMap xmlns="{default}"><k:Alias xmlns="{default}">
                        <k:sourceHref>image.png</k:sourceHref>
                    </k:Alias></k:ResourceMap>
                </k:Model></k:MultiGeometry></k:Placemark>
            </k:kml>"#
        );
        let kml: Kml = xml.parse().unwrap();
        let output = kml.to_string();
        let mut reader = quick_xml::NsReader::from_str(&output);
        loop {
            let (namespace, event) = reader.read_resolved_event().unwrap();
            match event {
                Event::Start(_) | Event::Empty(_) => assert_eq!(
                    namespace,
                    ResolveResult::Bound(Namespace(kml_ns.as_bytes())),
                    "{output}"
                ),
                Event::Eof => break,
                _ => {}
            }
        }
        let reread: Kml = output.parse().unwrap();
        assert_eq!(reread, kml);
        let Kml::KmlDocument(root) = reread else {
            panic!("Expected kml")
        };
        assert_eq!(root.version, kml::KmlVersion::V22);
        let [Kml::Placemark(p)] = &root.elements[..] else {
            panic!("Expected Placemark")
        };
        let Some(Geometry::MultiGeometry(g)) = &p.geometry else {
            panic!("Expected MultiGeometry")
        };
        let [Geometry::Model(m)] = &g.geometries[..] else {
            panic!("Expected Model")
        };
        assert_eq!(m.location.longitude, 22.);
        assert_eq!(m.orientation.as_ref().unwrap().tilt, 12.);
        assert_eq!(m.scale.as_ref().unwrap().z, 3.);
        assert_eq!(m.link.href.as_deref(), Some("mesh.dae"));
        assert_eq!(
            m.resource_map.as_ref().unwrap().aliases[0]
                .source_href
                .as_deref(),
            Some("image.png")
        );
    }
}

#[test]
fn xml_whitespace_between_tags_does_not_hide_fields_or_geometries() {
    for gap in ["&#9;", "&#10;", "&#13;", "&#x20;", "<![CDATA[ \t\r\n]]>"] {
        let xml = format!(
            "<MultiGeometry>{gap}<Point><coordinates>1,2</coordinates></Point>{gap}
                <Model>{gap}<Location>{gap}<latitude>5</latitude></Location>
                <Link>{gap}<href>x&#9;<![CDATA[ ]]>y</href></Link>{gap}</Model>{gap}
            </MultiGeometry>"
        );
        let kml: Kml = xml.parse().unwrap();
        let Kml::MultiGeometry(g) = &kml else {
            panic!("Expected MultiGeometry")
        };
        let [Geometry::Point(_), Geometry::Model(m)] = &g.geometries[..] else {
            panic!("Expected Point and Model")
        };
        assert_eq!(m.location.latitude, 5.);
        assert_eq!(m.link.href.as_deref(), Some("x\t y"));
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
        for source in [
            format!("<Link>{gap}<href>mesh.dae</href></Link>"),
            format!("<Location>{gap}<longitude>22</longitude></Location>"),
            format!(
                "<MultiGeometry>{gap}<Point><coordinates>1,2</coordinates></Point></MultiGeometry>"
            ),
        ] {
            assert_eq!(
                source.parse::<Kml>().unwrap(),
                source.replace(gap, "").parse::<Kml>().unwrap()
            );
        }
    }
    for invalid in ["&#xA0;", "&#65;", "&amp;", "<![CDATA[x]]>"] {
        let xml = format!("<Model>{invalid}<Location/><Link/></Model>");
        assert!(matches!(xml.parse::<Kml>(), Err(Error::InvalidXmlEvent(_))));
    }
}

#[test]
fn model_preserves_infinities_and_attribute_character_references() {
    let xml = r#"<Model xmlns:v="urn:vendor" v:attr="a&#13;b&#10;c&#9;d&amp;#9;&quot;">
        <Location><altitude>-INF</altitude></Location>
        <Scale><x>INF</x><y>-INF</y><z>3</z></Scale>
        <Link><href>a&#13;b</href><refreshInterval>INF</refreshInterval>
            <viewRefreshTime>-INF</viewRefreshTime><viewBoundScale>INF</viewBoundScale>
        </Link>
    </Model>"#;
    let kml: Kml = xml.parse().unwrap();
    let Kml::Model(model) = &kml else {
        panic!("Expected Model")
    };
    assert_eq!(model.attrs["v:attr"], "a\rb\nc\td&#9;\"");
    let output = kml.to_string();
    assert!(output.contains("<altitude>-INF</altitude>"));
    assert!(output.contains("<x>INF</x><y>-INF</y><z>3</z>"));
    assert!(output.contains("<refreshInterval>INF</refreshInterval>"));
    assert!(output.contains("<viewRefreshTime>-INF</viewRefreshTime>"));
    assert!(output.contains("<viewBoundScale>INF</viewBoundScale>"));
    assert!(output.contains("<href>a&#13;b</href>"));
    assert_eq!(output.parse::<Kml>().unwrap(), kml);
}

#[test]
fn other_kml_namespaces_cannot_replace_geometry_or_model_fields() {
    for other in [
        "http://earth.google.com/kml/2.1",
        "http://earth.google.com/kml/2.&#49;",
        "http://www.opengis.net/kml/2.3",
        "http://www.opengis.net/kml/2.&#51;",
    ] {
        let bindings = format!(
            r#"xmlns="http://www.opengis.net/kml/2.2" xmlns:v="{other}" xmlns:k="http://www.opengis.net/kml/2.&#50;""#
        );
        for extension in [
            "<v:Model/>",
            "<v:Model><v:Location/><v:Link><v:href>other</v:href></v:Link></v:Model>",
            "<v:Point><v:coordinates>5,6</v:coordinates></v:Point>",
        ] {
            let xml = format!(
                "<Placemark {bindings}><k:Point><k:coordinates>1,2</k:coordinates></k:Point>{extension}</Placemark>"
            );
            let kml: Kml = xml.parse().unwrap();
            let Kml::Placemark(p) = &kml else {
                panic!("Expected Placemark")
            };
            assert_eq!(p.geometry, Some(Geometry::Point(Point::new(1., 2., None))));
            assert_eq!(p.children.len(), 1);
            assert!(p.children[0].name.starts_with("v:"));
            assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
        }
        let xml = format!(
            "<MultiGeometry {bindings}><v:Model/><Model>
                <Location><latitude>12</latitude><v:latitude>31</v:latitude></Location>
                <Link><k:href>mesh.dae</k:href><v:href>other</v:href></Link>
                <v:Link><v:href>ignored</v:href></v:Link>
            </Model></MultiGeometry>"
        );
        let kml: Kml = xml.parse().unwrap();
        let Kml::MultiGeometry(g) = &kml else {
            panic!("Expected MultiGeometry")
        };
        let [Geometry::Model(model)] = &g.geometries[..] else {
            panic!("Expected one Model")
        };
        assert_eq!(model.location.latitude, 12.);
        assert_eq!(model.link.href.as_deref(), Some("mesh.dae"));
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn xml_line_endings_are_normalized_before_character_references() {
    let xml = "<Placemark><name>a\rb</name><description><![CDATA[a\r\nb]]></description>
        <Model><Location/><Link><href>a\r\nb&#13;c</href><viewFormat><![CDATA[a\rb]]></viewFormat></Link></Model>
    </Placemark>";
    let kml: Kml = xml.parse().unwrap();
    let Kml::Placemark(p) = &kml else {
        panic!("Expected Placemark")
    };
    assert_eq!(p.name.as_deref(), Some("a\nb"));
    assert_eq!(p.description.as_deref(), Some("a\nb"));
    let Some(Geometry::Model(m)) = &p.geometry else {
        panic!("Expected Model")
    };
    assert_eq!(m.link.href.as_deref(), Some("a\nb\rc"));
    assert_eq!(m.link.view_format.as_deref(), Some("a\nb"));
    assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
}

#[test]
fn unbound_container_keeps_prefixed_children_in_the_kml_namespace() {
    let ns = "http://www.opengis.net/kml/2.2";
    for child in ["<Model/>", "<Point><coordinates>1,2</coordinates></Point>"] {
        let xml =
            format!(r#"<Document xmlns:k="{ns}"><k:Placemark>{child}</k:Placemark></Document>"#);
        let kml: Kml = xml.parse().unwrap();
        let Kml::Document { attrs, elements } = &kml else {
            panic!("Expected Document")
        };
        assert!(!attrs.contains_key("xmlns"));
        let [Kml::Placemark(p)] = &elements[..] else {
            panic!("Expected Placemark")
        };
        assert_eq!(p.attrs["xmlns"], ns);
        assert!(p.geometry.is_none());
        assert_eq!(p.children[0].attrs["xmlns"], "");
        assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn prefixed_ring_and_style_override_local_default_bindings() {
    use quick_xml::events::Event;
    use quick_xml::name::{Namespace, ResolveResult};
    let ns = "http://www.opengis.net/kml/2.2";
    for (name, content) in [
        (
            "LinearRing",
            r#"<k:Placemark><k:Polygon><k:outerBoundaryIs><k:LinearRing xmlns="urn:vendor"><k:coordinates>0,0 1,0 1,1 0,0</k:coordinates></k:LinearRing></k:outerBoundaryIs></k:Polygon></k:Placemark>"#,
        ),
        (
            "IconStyle",
            r#"<k:Document><k:Style id="s"><k:IconStyle xmlns="urn:vendor"><k:scale>2</k:scale></k:IconStyle></k:Style></k:Document>"#,
        ),
    ] {
        let xml = format!(r#"<k:kml xmlns:k="{ns}">{content}</k:kml>"#);
        let kml: Kml = xml.parse().unwrap();
        let output = kml.to_string();
        let mut reader = quick_xml::NsReader::from_str(&output);
        let mut found = false;
        loop {
            let (namespace, event) = reader.read_resolved_event().unwrap();
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    assert_eq!(
                        namespace,
                        ResolveResult::Bound(Namespace(ns.as_bytes())),
                        "{output}"
                    );
                    found |= e.local_name().as_ref() == name.as_bytes();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        assert!(found, "{output}");
        assert_eq!(output.parse::<Kml>().unwrap(), kml);
    }
}

#[test]
fn standalone_link_and_resource_map_expand_empty_children_like_model() {
    let ns = "http://www.opengis.net/kml/2.2";
    let link = format!(r#"<Link xmlns="{ns}"><href/><refreshMode/></Link>"#);
    let map = format!(r#"<ResourceMap xmlns="{ns}"><Alias id="a"/></ResourceMap>"#);
    let xml = format!(r#"<Model xmlns="{ns}"><Location/>{link}{map}</Model>"#);
    let Kml::Model(model) = xml.parse::<Kml>().unwrap() else {
        panic!("Expected Model")
    };
    assert_eq!(model.link.href.as_deref(), Some(""));
    assert_eq!(model.link.refresh_mode, Some(RefreshMode::OnChange));
    let resources = model.resource_map.unwrap();
    assert_eq!(resources.aliases[0].attrs["id"], "a");
    for (empty, paired, expected) in [
        (
            &link,
            link.replace(
                "<href/><refreshMode/>",
                "<href></href><refreshMode></refreshMode>",
            ),
            Kml::Link(model.link),
        ),
        (
            &map,
            map.replace("/>", "></Alias>"),
            Kml::ResourceMap(resources),
        ),
    ] {
        for xml in [empty, &paired] {
            let kml: Kml = xml.parse().unwrap();
            assert_eq!(kml, expected, "{xml}");
            assert_eq!(kml.to_string().parse::<Kml>().unwrap(), kml);
        }
    }
}

#[test]
fn prefixed_rings_inherit_the_written_polygon_namespace() {
    use quick_xml::events::Event;
    use quick_xml::name::{Namespace, ResolveResult};
    let ns = "http://www.opengis.net/kml/2.2";
    let xml = format!(
        r#"<Polygon xmlns:k="{ns}">
            <k:outerBoundaryIs><k:LinearRing><k:coordinates>0,0 4,0 4,4 0,0</k:coordinates></k:LinearRing></k:outerBoundaryIs>
            <k:innerBoundaryIs><k:LinearRing><k:coordinates>2,1 3,2 3,1 2,1</k:coordinates></k:LinearRing></k:innerBoundaryIs>
            <k:innerBoundaryIs xmlns="{ns}"><LinearRing><coordinates>1,0.5 1.5,1 1.5,0.5 1,0.5</coordinates></LinearRing></k:innerBoundaryIs>
        </Polygon>"#
    );
    let kml: Kml = xml.parse().unwrap();
    let output = kml.to_string();
    let mut reader = quick_xml::NsReader::from_str(&output);
    let mut rings = 0;
    loop {
        let (namespace, event) = reader.read_resolved_event().unwrap();
        match event {
            Event::Start(e) if e.local_name().as_ref() == b"LinearRing" => {
                assert_eq!(
                    namespace,
                    ResolveResult::Bound(Namespace(ns.as_bytes())),
                    "{output}"
                );
                rings += 1;
            }
            Event::Start(e) if e.local_name().as_ref() == b"Polygon" => {
                assert_eq!(namespace, ResolveResult::Unbound, "{output}");
            }
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(rings, 3);
    assert_eq!(output.parse::<Kml>().unwrap(), kml);
}
