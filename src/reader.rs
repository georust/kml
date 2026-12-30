//! Module for reading KML sources into Rust types
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::marker::PhantomData;
use std::path::Path;
use std::str;
use std::str::FromStr;

use num_traits::{Float, One, Zero};
use quick_xml::events::attributes::Attributes;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::NsReader;

use crate::errors::Error;
use crate::types::geom_props::GeomProps;
use crate::types::{
    self, coords_from_str, Alias, BalloonStyle, ColorMode, Coord, CoordType, Data, Element, Folder,
    Geometry, Icon, IconStyle, Kml, KmlDocument, KmlVersion, LabelStyle, LineString, LineStyle,
    LinearRing, Link, LinkTypeIcon, ListStyle, Location, Model, MultiGeometry, Orientation, Pair,
    Placemark, Point, PolyStyle, Polygon, RefreshMode, ResourceMap, Scale, SchemaData,
    SimpleArrayData, SimpleData, Style, StyleMap, Units, Vec2, ViewRefreshMode,
};

/// Main struct for reading KML documents
pub struct KmlReader<B: BufRead, T: CoordType + FromStr + Default = f64> {
    reader: NsReader<B>,
    buf: Vec<u8>,
    _version: KmlVersion, // TODO: How to incorporate this so it can be set before parsing?
    _phantom: PhantomData<T>,
}

impl<T> KmlReader<&[u8], T>
where
    T: CoordType + FromStr + Default,
{
    /// Parse KML from string
    ///
    /// # Example
    ///
    /// ```
    /// use kml::{Kml, KmlReader};
    ///
    /// let point_str = "<Point><coordinates>1,1,1</coordinates></Point>";
    /// let kml_point: Kml<f64> = KmlReader::from_string(point_str).read().unwrap();
    /// ```
    pub fn from_string(s: &str) -> KmlReader<&[u8], T> {
        KmlReader::<&[u8], T>::from_xml_reader(NsReader::<&[u8]>::from_str(s))
    }
}

impl<T> KmlReader<BufReader<File>, T>
where
    T: CoordType + FromStr + Default,
{
    /// Read KML from a file path
    ///
    /// # Example
    ///
    /// ```
    /// use std::path::Path;
    /// use kml::KmlReader;
    ///
    /// let poly_path = Path::new(env!("CARGO_MANIFEST_DIR"))
    ///     .join("tests")
    ///     .join("fixtures")
    ///     .join("polygon.kml");
    /// let mut kml_reader = KmlReader::<_, f64>::from_path(poly_path).unwrap();
    /// let kml = kml_reader.read().unwrap();
    /// ```
    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<KmlReader<BufReader<File>, T>, Error> {
        Ok(KmlReader::<BufReader<File>, T>::from_xml_reader(
            NsReader::from_file(path)?,
        ))
    }
}

impl<B: BufRead, T> KmlReader<B, T>
where
    T: CoordType + FromStr + Default,
{
    /// Read from any generic reader type
    pub fn from_reader(r: B) -> KmlReader<B, T> {
        KmlReader::<B, T>::from_xml_reader(NsReader::from_reader(r))
    }

    fn from_xml_reader(mut reader: NsReader<B>) -> KmlReader<B, T> {
        let config = reader.config_mut();
        config.trim_text(false);
        KmlReader {
            reader,
            buf: Vec::new(),
            _version: KmlVersion::Unknown,
            _phantom: PhantomData,
        }
    }

    /// Read content into [`Kml`](enum.Kml.html)
    ///
    /// # Example
    ///
    /// ```
    /// use kml::{Kml, KmlReader};
    ///
    /// let point_str = "<Point><coordinates>1,1,1</coordinates></Point>";
    /// let kml_point: Kml<f64> = KmlReader::from_string(point_str).read().unwrap();
    /// ```
    pub fn read(&mut self) -> Result<Kml<T>, Error> {
        let mut result = self.read_elements(false, None, None)?;
        // Converts multiple items at the same level to KmlDocument
        match result.len().cmp(&1) {
            Ordering::Greater => Ok(Kml::KmlDocument(KmlDocument {
                elements: result,
                ..Default::default()
            })),
            Ordering::Equal => Ok(result.remove(0)),
            Ordering::Less => Err(Error::NoElements),
        }
    }

    /// Skip XML whitespace between tags, regardless of how it was encoded.
    /// Text-bearing readers use the raw event stream so these characters are
    /// retained in scalar values and mixed content.
    fn next_event(&mut self) -> Result<Event<'static>, Error> {
        loop {
            self.buf.clear();
            let e = self.reader.read_event_into(&mut self.buf)?.into_owned();
            let whitespace = match &e {
                Event::Text(t) => t.iter().copied().all(quick_xml::utils::is_whitespace),
                Event::CData(t) => t.iter().copied().all(quick_xml::utils::is_whitespace),
                Event::GeneralRef(r) => matches!(
                    r.resolve_char_ref()
                        .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?,
                    Some(' ' | '\t' | '\r' | '\n')
                ),
                _ => false,
            };
            if whitespace {
                continue;
            }
            return Ok(e);
        }
    }

    fn preserve_space(attrs: &HashMap<String, String>, inherited: bool) -> bool {
        match attrs.get("xml:space").map(String::as_str) {
            Some("preserve") => true,
            Some("default") => false,
            _ => inherited,
        }
    }

    fn read_elements(
        &mut self,
        inherited_space: bool,
        parent_namespace: Option<&'static str>,
        mut folder: Option<&mut Folder<T>>,
    ) -> Result<Vec<Kml<T>>, Error> {
        let mut elements: Vec<Kml<T>> = Vec::new();
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Empty(e)
                    if e.local_name().as_ref() == b"Model"
                        && self.is_kml_element(&e, parent_namespace) =>
                {
                    return Err(Error::InvalidGeometry(
                        "Model requires Location and Link".into(),
                    ));
                }
                Event::Empty(e) if !self.is_kml_element(&e, parent_namespace) => {
                    elements.push(Kml::Element(self.read_extension(
                        &e,
                        true,
                        parent_namespace,
                        inherited_space,
                    )?));
                }
                Event::Start(ref e) if !self.is_kml_element(e, parent_namespace) => {
                    elements.push(Kml::Element(self.read_extension(
                        e,
                        false,
                        parent_namespace,
                        inherited_space,
                    )?));
                }
                Event::Start(ref mut e) => {
                    let attrs = self.typed_attrs(e, parent_namespace)?;
                    let namespace = self.kml_namespace(e);
                    let preserve_space = Self::preserve_space(&attrs, inherited_space);
                    match e.local_name().as_ref() {
                        b"kml" => elements.push(Kml::KmlDocument(self.read_kml_document(
                            attrs,
                            preserve_space,
                            namespace,
                        )?)),
                        b"Scale" => elements.push(Kml::Scale(self.read_scale(attrs, namespace)?)),
                        b"Orientation" => elements
                            .push(Kml::Orientation(self.read_orientation(attrs, namespace)?)),
                        b"Point" => elements.push(Kml::Point(self.read_point(attrs)?)),
                        b"Location" => {
                            elements.push(Kml::Location(self.read_location(attrs, namespace)?))
                        }
                        b"LineString" => {
                            elements.push(Kml::LineString(self.read_line_string(attrs)?))
                        }
                        b"LinearRing" => {
                            elements.push(Kml::LinearRing(self.read_linear_ring(attrs)?))
                        }
                        b"Polygon" => {
                            elements.push(Kml::Polygon(self.read_polygon(attrs, namespace)?))
                        }
                        b"Model" => elements.push(Kml::Model(self.read_model(e, attrs)?)),
                        b"MultiGeometry" => elements.push(Kml::MultiGeometry(
                            self.read_multi_geometry(attrs, namespace)?,
                        )),
                        b"Placemark" => elements.push(Kml::Placemark(self.read_placemark(
                            attrs,
                            namespace,
                            preserve_space,
                        )?)),
                        b"Document" => elements.push(Kml::Document {
                            attrs,
                            elements: self.read_elements(preserve_space, namespace, None)?,
                        }),
                        b"Folder" => elements.push(Kml::Folder(self.read_folder(
                            attrs,
                            preserve_space,
                            namespace,
                        )?)),
                        b"Style" => elements.push(Kml::Style(self.read_style(attrs, namespace)?)),
                        b"StyleMap" => elements.push(Kml::StyleMap(self.read_style_map(attrs)?)),
                        b"Pair" => elements.push(Kml::Pair(self.read_pair(attrs)?)),
                        b"BalloonStyle" => {
                            elements.push(Kml::BalloonStyle(self.read_balloon_style(attrs)?))
                        }
                        b"IconStyle" => elements.push(Kml::IconStyle(self.read_icon_style(attrs)?)),
                        b"Link" => elements.push(Kml::Link(
                            self.with_expanded_empty(|r| r.read_link(attrs, namespace))?,
                        )),
                        b"Icon" => {
                            elements.push(Kml::LinkTypeIcon(self.read_link_type_icon(attrs)?))
                        }
                        b"ResourceMap" => elements.push(Kml::ResourceMap(
                            self.with_expanded_empty(|r| r.read_resource_map(attrs, namespace))?,
                        )),
                        b"Alias" => elements.push(Kml::Alias(self.read_alias(attrs, namespace)?)),
                        b"Data" => elements.push(Kml::Data(self.read_data(attrs)?)),
                        b"SchemaData" => {
                            elements.push(Kml::SchemaData(self.read_schema_data(attrs)?))
                        }
                        b"SimpleArrayData" => {
                            elements.push(Kml::SimpleArrayData(self.read_simple_array_data(attrs)?))
                        }
                        b"SimpleData" => {
                            elements.push(Kml::SimpleData(self.read_simple_data(attrs)?))
                        }
                        b"LabelStyle" => {
                            elements.push(Kml::LabelStyle(self.read_label_style(attrs)?))
                        }
                        b"LineStyle" => elements.push(Kml::LineStyle(self.read_line_style(attrs)?)),
                        b"PolyStyle" => elements.push(Kml::PolyStyle(self.read_poly_style(attrs)?)),
                        b"ListStyle" => elements.push(Kml::ListStyle(self.read_list_style(attrs)?)),
                        _ => {
                            let element =
                                self.read_extension(e, false, parent_namespace, inherited_space)?;
                            // Only KML children reach this branch. Match metadata here,
                            // while foreign elements with the same local name are distinct.
                            match (folder.as_deref_mut(), e.local_name().as_ref()) {
                                (Some(f), b"name") => f.name = element.content,
                                (Some(f), b"description") => f.description = element.content,
                                (Some(f), b"styleUrl") => f.style_url = element.content,
                                _ => elements.push(Kml::Element(element)),
                            }
                        }
                    };
                }
                Event::End(ref mut e) => match e.local_name().as_ref() {
                    b"Folder" | b"Document" => break,
                    _ => {}
                },
                Event::Decl(_)
                | Event::CData(_)
                | Event::Empty(_)
                | Event::Text(_)
                | Event::GeneralRef(_) => {}
                Event::Eof => break,
                Event::Comment(_) | Event::PI(_) => {}
                x => return Err(Error::InvalidInput(format!("{x:?}"))),
            };
        }

        Ok(elements)
    }

    fn read_kml_document(
        &mut self,
        attrs: HashMap<String, String>,
        preserve_space: bool,
        namespace: Option<&'static str>,
    ) -> Result<KmlDocument<T>, Error> {
        let version = match attrs.get("xmlns").or_else(|| attrs.get("xmlns:kml")) {
            Some(xmlns) => KmlVersion::from_str(xmlns).unwrap_or_default(),
            None => KmlVersion::default(),
        };
        Ok(KmlDocument {
            version,
            attrs,
            elements: self.read_elements(preserve_space, namespace, None)?,
        })
    }

    // quick-xml resolves namespaces to the raw attribute bytes, including
    // character references. Compare and emit their decoded values.
    fn namespace_uri(ns: Namespace<'_>) -> Result<std::borrow::Cow<'_, str>, Error> {
        let uri = str::from_utf8(ns.into_inner())
            .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?;
        quick_xml::escape::unescape(uri).map_err(|err| Error::InvalidXmlEvent(err.to_string()))
    }

    fn kml_namespace(&self, e: &BytesStart<'_>) -> Option<&'static str> {
        const URIS: &[&str] = &[
            "http://www.opengis.net/kml/2.2",
            "http://www.opengis.net/kml/2.3",
            "http://earth.google.com/kml/2.2",
            "http://earth.google.com/kml/2.1",
            "http://earth.google.com/kml/2.0",
        ];
        let ResolveResult::Bound(ns) = self.reader.resolver().resolve_element(e.name()).0 else {
            return None;
        };
        let uri = Self::namespace_uri(ns).ok()?;
        URIS.iter().copied().find(|&candidate| candidate == uri)
    }

    fn is_kml_element(&self, e: &BytesStart<'_>, parent_namespace: Option<&str>) -> bool {
        // A supported URI may start a document or fragment. Once a parent
        // binds a namespace, even another KML version is an extension.
        if let Some(uri) = self.kml_namespace(e) {
            parent_namespace.is_none() || parent_namespace == Some(uri)
        } else {
            parent_namespace.is_none()
                && matches!(
                    self.reader.resolver().resolve_element(e.name()).0,
                    ResolveResult::Unbound
                )
        }
    }

    fn typed_attrs(
        &self,
        e: &BytesStart<'_>,
        parent_namespace: Option<&str>,
    ) -> Result<HashMap<String, String>, Error> {
        let mut attrs = Self::read_attrs(e.attributes())?;
        // Typed tags are written without prefixes. Bind the KML namespace
        // where it starts (including inside an unbound fragment) or where
        // a local default declaration would otherwise override it.
        if let Some(ns) = self.kml_namespace(e) {
            if parent_namespace != Some(ns) || attrs.contains_key("xmlns") {
                attrs.insert("xmlns".into(), ns.into());
            }
        }
        Ok(attrs)
    }

    // Preserve the source default binding at the boundary of an opaque
    // subtree. Even a prefixed wrapper can contain unprefixed descendants.
    fn read_extension(
        &mut self,
        e: &BytesStart<'_>,
        empty: bool,
        parent_namespace: Option<&'static str>,
        preserve_space: bool,
    ) -> Result<Element, Error> {
        let mut element = Self::empty_extension(e)?;
        if let Some(parent) = parent_namespace.filter(|_| !element.attrs.contains_key("xmlns")) {
            let default = match self.reader.resolver().resolve_prefix(None, true) {
                ResolveResult::Bound(ns) => Self::namespace_uri(ns)?,
                _ => "".into(),
            };
            if default != parent {
                element.attrs.insert("xmlns".into(), default.into_owned());
            }
        }
        if empty {
            Ok(element)
        } else {
            self.read_element(e, element, preserve_space)
        }
    }

    fn skip_element(&mut self, e: &BytesStart<'_>) -> Result<(), Error> {
        self.reader.read_to_end_into(e.name(), &mut self.buf)?;
        Ok(())
    }

    // Model components can contain extension subtrees. Consume each one as a
    // unit so its descendants cannot be mistaken for the parent's own fields.
    fn next_model_child(
        &mut self,
        parent: &str,
        namespace: Option<&str>,
    ) -> Result<Option<BytesStart<'static>>, Error> {
        loop {
            match self.next_event()? {
                Event::Start(e) if self.is_kml_element(&e, namespace) => return Ok(Some(e)),
                Event::Start(e) => self.skip_element(&e)?,
                Event::End(e) if e.local_name().as_ref() == parent.as_bytes() => return Ok(None),
                Event::Comment(_) | Event::PI(_) | Event::Empty(_) => {}
                Event::Eof => return Err(Error::InvalidXmlEvent(format!("Unclosed {parent}"))),
                e => return Err(Error::InvalidXmlEvent(format!("{e:?}"))),
            }
        }
    }

    fn read_scale(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Scale<T>, Error> {
        let mut x = One::one();
        let mut y = One::one();
        let mut z = One::one();

        while let Some(e) = self.next_model_child("Scale", namespace)? {
            match e.local_name().as_ref() {
                b"x" => x = self.read_float_or(One::one())?,
                b"y" => y = self.read_float_or(One::one())?,
                b"z" => z = self.read_float_or(One::one())?,
                _ => self.skip_element(&e)?,
            }
        }
        Ok(Scale { x, y, z, attrs })
    }

    fn read_orientation(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Orientation<T>, Error> {
        let mut roll = Zero::zero();
        let mut tilt = Zero::zero();
        let mut heading = Zero::zero();

        while let Some(e) = self.next_model_child("Orientation", namespace)? {
            match e.local_name().as_ref() {
                b"roll" => roll = self.read_float_or(Zero::zero())?,
                b"tilt" => tilt = self.read_float_or(Zero::zero())?,
                b"heading" => heading = self.read_float_or(Zero::zero())?,
                _ => self.skip_element(&e)?,
            }
        }
        Ok(Orientation {
            roll,
            tilt,
            heading,
            attrs,
        })
    }

    fn read_point(&mut self, attrs: HashMap<String, String>) -> Result<Point<T>, Error> {
        let mut props = self.read_geom_props(b"Point")?;
        if props.coords.is_empty() {
            return Err(Error::InvalidGeometry(
                "Point must contain a coordinate".to_string(),
            ));
        }
        Ok(Point {
            coord: props.coords.remove(0),
            altitude_mode: props.altitude_mode,
            extrude: props.extrude,
            attrs,
        })
    }

    fn read_location(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Location<T>, Error> {
        let mut longitude = Zero::zero();
        let mut latitude = Zero::zero();
        let mut altitude = Zero::zero();

        while let Some(e) = self.next_model_child("Location", namespace)? {
            match e.local_name().as_ref() {
                b"longitude" => longitude = self.read_float_or(Zero::zero())?,
                b"latitude" => latitude = self.read_float_or(Zero::zero())?,
                b"altitude" => altitude = self.read_float_or(Zero::zero())?,
                _ => self.skip_element(&e)?,
            }
        }
        Ok(Location {
            longitude,
            latitude,
            altitude,
            attrs,
        })
    }

    fn read_line_string(&mut self, attrs: HashMap<String, String>) -> Result<LineString<T>, Error> {
        let props = self.read_geom_props(b"LineString")?;
        Ok(LineString {
            coords: props.coords,
            altitude_mode: props.altitude_mode,
            extrude: props.extrude,
            tessellate: props.tessellate,
            attrs,
        })
    }

    fn read_linear_ring(&mut self, attrs: HashMap<String, String>) -> Result<LinearRing<T>, Error> {
        let props = self.read_geom_props(b"LinearRing")?;
        Ok(LinearRing {
            coords: props.coords,
            altitude_mode: props.altitude_mode,
            extrude: props.extrude,
            tessellate: props.tessellate,
            attrs,
        })
    }

    fn read_polygon(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Polygon<T>, Error> {
        let mut outer: LinearRing<T> = LinearRing::default();
        let mut inner: Vec<LinearRing<T>> = Vec::new();
        let mut altitude_mode = types::AltitudeMode::default();
        let mut extrude = false;
        let mut tessellate = false;

        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"outerBoundaryIs" => {
                        // Boundary wrappers are written without attributes, so both
                        // rings inherit the output default namespace from Polygon.
                        let mut outer_ring = self.read_boundary(b"outerBoundaryIs", namespace)?;
                        if outer_ring.is_empty() {
                            return Err(Error::InvalidGeometry(
                                "Polygon must have an outer boundary".to_string(),
                            ));
                        }
                        outer = outer_ring.remove(0);
                    }
                    b"innerBoundaryIs" => {
                        inner.append(&mut self.read_boundary(b"innerBoundaryIs", namespace)?);
                    }
                    b"altitudeMode" => {
                        altitude_mode = types::AltitudeMode::from_str(&self.read_str()?)?
                    }
                    b"extrude" => extrude = self.read_str()? == "1",
                    b"tessellate" => tessellate = self.read_str()? == "1",
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"Polygon" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(Polygon {
            outer,
            inner,
            altitude_mode,
            extrude,
            tessellate,
            attrs,
        })
    }

    fn read_model(
        &mut self,
        start: &BytesStart<'_>,
        attrs: HashMap<String, String>,
    ) -> Result<Model<T>, Error> {
        let namespace = self.kml_namespace(start);
        self.with_expanded_empty(|r| r.read_model_contents(attrs, namespace))
    }

    // Treat self-closing children like start/end pairs for Model and its
    // standalone components, restoring the surrounding reader even on error.
    fn with_expanded_empty<R>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let expand_empty = self.reader.config().expand_empty_elements;
        self.reader.config_mut().expand_empty_elements = true;
        let result = read(self);
        self.reader.config_mut().expand_empty_elements = expand_empty;
        result
    }

    fn read_model_contents(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Model<T>, Error> {
        let mut altitude_mode = types::AltitudeMode::default();
        let mut sea_floor_altitude_mode = None;
        let mut location = None;
        let mut orientation = None;
        let mut scale = None;
        let mut link = None;
        let mut resource_map = None;

        while let Some(e) = self.next_model_child("Model", namespace)? {
            let attrs = self.typed_attrs(&e, namespace)?;
            match e.local_name().as_ref() {
                b"altitudeMode" => altitude_mode = self.read_enum_or_default()?,
                b"seaFloorAltitudeMode" => {
                    sea_floor_altitude_mode = Some(self.read_str()?.trim().parse()?)
                }
                b"Location" => location = Some(self.read_location(attrs, self.kml_namespace(&e))?),
                b"Orientation" => {
                    orientation = Some(self.read_orientation(attrs, self.kml_namespace(&e))?)
                }
                b"Scale" => scale = Some(self.read_scale(attrs, self.kml_namespace(&e))?),
                b"Link" => link = Some(self.read_link(attrs, self.kml_namespace(&e))?),
                b"ResourceMap" => {
                    resource_map = Some(self.read_resource_map(attrs, self.kml_namespace(&e))?)
                }
                _ => self.skip_element(&e)?,
            }
        }

        Ok(Model {
            altitude_mode,
            sea_floor_altitude_mode,
            location: location
                .ok_or_else(|| Error::InvalidGeometry("Model requires Location".into()))?,
            orientation,
            scale,
            link: link.ok_or_else(|| Error::InvalidGeometry("Model requires Link".into()))?,
            resource_map,
            attrs,
        })
    }

    fn read_multi_geometry(
        &mut self,
        attrs: HashMap<String, String>,
        parent_namespace: Option<&'static str>,
    ) -> Result<MultiGeometry<T>, Error> {
        let mut geometries: Vec<Geometry<T>> = Vec::new();
        loop {
            match self.next_event()? {
                Event::Empty(e)
                    if e.local_name().as_ref() == b"Model"
                        && self.is_kml_element(&e, parent_namespace) =>
                {
                    return Err(Error::InvalidGeometry(
                        "Model requires Location and Link".into(),
                    ));
                }
                Event::Start(e) if self.is_kml_element(&e, parent_namespace) => {
                    let attrs = self.typed_attrs(&e, parent_namespace)?;
                    match e.local_name().as_ref() {
                        b"Point" => geometries.push(Geometry::Point(self.read_point(attrs)?)),
                        b"LineString" => {
                            geometries.push(Geometry::LineString(self.read_line_string(attrs)?))
                        }
                        b"LinearRing" => {
                            geometries.push(Geometry::LinearRing(self.read_linear_ring(attrs)?))
                        }
                        b"Polygon" => geometries.push(Geometry::Polygon(
                            self.read_polygon(attrs, self.kml_namespace(&e))?,
                        )),
                        b"Model" => {
                            geometries.push(Geometry::Model(Box::new(self.read_model(&e, attrs)?)))
                        }
                        b"MultiGeometry" => geometries.push(Geometry::MultiGeometry(
                            self.read_multi_geometry(attrs, self.kml_namespace(&e))?,
                        )),
                        _ => self.skip_element(&e)?,
                    }
                }
                Event::Start(e) => self.skip_element(&e)?,
                Event::End(e) if e.local_name().as_ref() == b"MultiGeometry" => break,
                Event::Empty(_) | Event::Comment(_) | Event::PI(_) => {}
                e => return Err(Error::InvalidXmlEvent(format!("{e:?}"))),
            }
        }
        Ok(MultiGeometry { geometries, attrs })
    }

    fn read_placemark(
        &mut self,
        attrs: HashMap<String, String>,
        parent_namespace: Option<&'static str>,
        preserve_space: bool,
    ) -> Result<Placemark<T>, Error> {
        let mut name: Option<String> = None;
        let mut description: Option<String> = None;
        let mut geometry: Option<Geometry<T>> = None;
        let mut children: Vec<Element> = Vec::new();
        let mut style_url: Option<String> = None;

        loop {
            let e = self.next_event()?;
            match e {
                Event::Empty(e)
                    if e.local_name().as_ref() == b"Model"
                        && self.is_kml_element(&e, parent_namespace) =>
                {
                    return Err(Error::InvalidGeometry(
                        "Model requires Location and Link".into(),
                    ));
                }
                Event::Empty(e) if !self.is_kml_element(&e, parent_namespace) => {
                    children.push(self.read_extension(
                        &e,
                        true,
                        parent_namespace,
                        preserve_space,
                    )?);
                }
                Event::Start(ref e) if !self.is_kml_element(e, parent_namespace) => {
                    children.push(self.read_extension(
                        e,
                        false,
                        parent_namespace,
                        preserve_space,
                    )?);
                }
                Event::Start(ref e) => {
                    let attrs = self.typed_attrs(e, parent_namespace)?;
                    match e.local_name().as_ref() {
                        b"name" => name = Some(self.read_str()?),
                        b"description" => description = Some(self.read_str()?),
                        b"styleUrl" => style_url = Some(self.read_str()?),
                        b"Point" => geometry = Some(Geometry::Point(self.read_point(attrs)?)),
                        b"LineString" => {
                            geometry = Some(Geometry::LineString(self.read_line_string(attrs)?))
                        }
                        b"LinearRing" => {
                            geometry = Some(Geometry::LinearRing(self.read_linear_ring(attrs)?))
                        }
                        b"Polygon" => {
                            geometry = Some(Geometry::Polygon(
                                self.read_polygon(attrs, self.kml_namespace(e))?,
                            ))
                        }
                        b"Model" => {
                            geometry = Some(Geometry::Model(Box::new(self.read_model(e, attrs)?)))
                        }
                        b"MultiGeometry" => {
                            geometry = Some(Geometry::MultiGeometry(
                                self.read_multi_geometry(attrs, self.kml_namespace(e))?,
                            ))
                        }
                        _ => children.push(self.read_extension(
                            e,
                            false,
                            parent_namespace,
                            preserve_space,
                        )?),
                    }
                }
                Event::End(ref e) if e.local_name().as_ref() == b"Placemark" => {
                    break;
                }
                Event::Eof => return Err(Error::InvalidXmlEvent("Unclosed Placemark".into())),
                _ => {}
            }
        }
        Ok(Placemark {
            name,
            description,
            style_url,
            geometry,
            attrs,
            children,
        })
    }

    fn read_folder(
        &mut self,
        attrs: HashMap<String, String>,
        preserve_space: bool,
        namespace: Option<&'static str>,
    ) -> Result<Folder<T>, Error> {
        let mut folder = Folder {
            attrs,
            ..Default::default()
        };
        folder.elements = self.read_elements(preserve_space, namespace, Some(&mut folder))?;
        Ok(folder)
    }

    fn read_style(
        &mut self,
        mut attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Style, Error> {
        let mut style = Style {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => {
                    let attrs = self.typed_attrs(e, namespace)?;
                    match e.local_name().as_ref() {
                        b"BalloonStyle" => style.balloon = Some(self.read_balloon_style(attrs)?),
                        b"IconStyle" => style.icon = Some(self.read_icon_style(attrs)?),
                        b"LabelStyle" => style.label = Some(self.read_label_style(attrs)?),
                        b"LineStyle" => style.line = Some(self.read_line_style(attrs)?),
                        b"PolyStyle" => style.poly = Some(self.read_poly_style(attrs)?),
                        b"ListStyle" => style.list = Some(self.read_list_style(attrs)?),
                        _ => {}
                    }
                }
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"Style" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(style)
    }

    fn read_style_map(&mut self, mut attrs: HashMap<String, String>) -> Result<StyleMap, Error> {
        let mut style_map = StyleMap {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => {
                    if e.local_name().as_ref() == b"Pair" {
                        let pair_attrs = Self::read_attrs(e.attributes())?;
                        style_map.pairs.push(self.read_pair(pair_attrs)?);
                    }
                }
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"StyleMap" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(style_map)
    }

    fn read_pair(&mut self, attrs: HashMap<String, String>) -> Result<Pair, Error> {
        let mut pair = Pair {
            attrs,
            ..Pair::default()
        };

        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"key" => pair.key = self.read_str()?,
                    b"styleUrl" => pair.style_url = self.read_str()?,
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"Pair" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(pair)
    }

    fn read_icon_style(&mut self, mut attrs: HashMap<String, String>) -> Result<IconStyle, Error> {
        let mut icon_style = IconStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => {
                    let attrs = Self::read_attrs(e.attributes())?;
                    match e.local_name().as_ref() {
                        b"scale" => icon_style.scale = self.read_float()?,
                        b"heading" => icon_style.heading = self.read_float()?,
                        b"hotSpot" => {
                            let x_val = attrs.get("x");
                            let y_val = attrs.get("y");
                            let xunits = attrs.get("xunits");
                            let yunits = attrs.get("yunits");
                            if let (Some(x_str), Some(y_str)) = (x_val, y_val) {
                                let x: f64 = x_str
                                    .parse()
                                    .map_err(|_| Error::NumParse(x_str.to_string()))?;
                                let y: f64 = y_str
                                    .parse()
                                    .map_err(|_| Error::NumParse(y_str.to_string()))?;
                                let xunits = xunits
                                    .map_or_else(|| Ok(Units::default()), |units| units.parse())?;
                                let yunits = yunits
                                    .map_or_else(|| Ok(Units::default()), |units| units.parse())?;
                                icon_style.hot_spot = Some(Vec2 {
                                    x,
                                    y,
                                    xunits,
                                    yunits,
                                });
                            }
                        }
                        b"Icon" => icon_style.icon = self.read_basic_link_type_icon(attrs)?,
                        b"color" => icon_style.color = self.read_str()?,
                        b"colorMode" => {
                            icon_style.color_mode = self.read_str()?.parse::<ColorMode>()?
                        }
                        _ => {}
                    }
                }
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"IconStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(icon_style)
    }

    fn read_basic_link_type_icon(&mut self, attrs: HashMap<String, String>) -> Result<Icon, Error> {
        let mut href = String::new();
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => {
                    if e.local_name().as_ref() == b"href" {
                        href = self.read_str()?;
                    }
                }
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"Icon" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(Icon { href, attrs })
    }

    fn read_link_type_icon(
        &mut self,
        attrs: HashMap<String, String>,
    ) -> Result<LinkTypeIcon, Error> {
        let mut icon = LinkTypeIcon {
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"href" => icon.href = Some(self.read_str()?),
                    b"refreshMode" => {
                        icon.refresh_mode = Some(RefreshMode::from_str(&self.read_str()?)?);
                    }
                    b"refreshInterval" => icon.refresh_interval = self.read_float()?,
                    b"viewRefreshMode" => {
                        icon.view_refresh_mode = Some(ViewRefreshMode::from_str(&self.read_str()?)?)
                    }
                    b"viewRefreshTime" => icon.view_refresh_time = self.read_float()?,
                    b"viewBoundScale" => icon.view_bound_scale = self.read_float()?,
                    b"viewFormat" => icon.view_format = Some(self.read_str()?),
                    b"httpQuery" => icon.http_query = Some(self.read_str()?),
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"Icon" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(icon)
    }

    fn read_link(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Link, Error> {
        let mut link = Link {
            attrs,
            ..Default::default()
        };
        while let Some(e) = self.next_model_child("Link", namespace)? {
            match e.local_name().as_ref() {
                b"href" => link.href = Some(self.read_str()?),
                b"refreshMode" => link.refresh_mode = Some(self.read_enum_or_default()?),
                b"refreshInterval" => {
                    link.refresh_interval = self.read_float_or(link.refresh_interval)?
                }
                b"viewRefreshMode" => link.view_refresh_mode = Some(self.read_enum_or_default()?),
                b"viewRefreshTime" => {
                    link.view_refresh_time = self.read_float_or(link.view_refresh_time)?
                }
                b"viewBoundScale" => {
                    link.view_bound_scale = self.read_float_or(link.view_bound_scale)?
                }
                b"viewFormat" => link.view_format = Some(self.read_str()?),
                b"httpQuery" => link.http_query = Some(self.read_str()?),
                _ => self.skip_element(&e)?,
            }
        }
        Ok(link)
    }

    fn read_resource_map(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<ResourceMap, Error> {
        let mut resource_map = ResourceMap {
            attrs,
            ..Default::default()
        };

        while let Some(e) = self.next_model_child("ResourceMap", namespace)? {
            match e.local_name().as_ref() {
                b"Alias" => {
                    let attrs = self.typed_attrs(&e, namespace)?;
                    resource_map
                        .aliases
                        .push(self.read_alias(attrs, self.kml_namespace(&e))?);
                }
                _ => self.skip_element(&e)?,
            }
        }

        Ok(resource_map)
    }

    fn read_alias(
        &mut self,
        attrs: HashMap<String, String>,
        namespace: Option<&str>,
    ) -> Result<Alias, Error> {
        let mut alias = Alias {
            attrs,
            ..Default::default()
        };

        while let Some(e) = self.next_model_child("Alias", namespace)? {
            match e.local_name().as_ref() {
                b"targetHref" => alias.target_href = Some(self.read_str()?),
                b"sourceHref" => alias.source_href = Some(self.read_str()?),
                _ => self.skip_element(&e)?,
            }
        }

        Ok(alias)
    }

    fn read_data(&mut self, mut attrs: HashMap<String, String>) -> Result<Data, Error> {
        let mut kml_data = Data {
            name: attrs.remove("name"),
            uom: attrs.remove("uom"),
            attrs,
            ..Default::default()
        };
        loop {
            let e = self.next_event()?;
            match e {
                Event::Start(e) => match e.local_name().as_ref() {
                    b"displayName" => {
                        kml_data.display_name = self.read_str().ok();
                    }
                    b"value" => {
                        kml_data.value = self.read_str()?;
                    }
                    _ => {}
                },
                Event::End(e) => {
                    if e.local_name().as_ref() == b"Data" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => {}
            }
        }
        Ok(kml_data)
    }

    fn read_schema_data(&mut self, attrs: HashMap<String, String>) -> Result<SchemaData, Error> {
        let mut schema_data = SchemaData {
            attrs,
            ..Default::default()
        };

        loop {
            let e = self.next_event()?;
            match e {
                Event::Start(e) => match e.local_name().as_ref() {
                    b"SimpleData" => {
                        let attrs = Self::read_attrs(e.attributes())?;
                        if let Ok(simple_data) = self.read_simple_data(attrs) {
                            schema_data.data.push(simple_data);
                        }
                    }
                    b"SimpleArrayData" => {
                        let attrs = Self::read_attrs(e.attributes())?;
                        if let Ok(simple_array_data) = self.read_simple_array_data(attrs) {
                            schema_data.arrays.push(simple_array_data);
                        }
                    }
                    _ => {}
                },
                Event::End(e) if e.local_name().as_ref() == b"SchemaData" => {
                    break;
                }
                _ => {}
            }
        }

        Ok(schema_data)
    }

    fn read_simple_array_data(
        &mut self,
        mut attrs: HashMap<String, String>,
    ) -> Result<SimpleArrayData, Error> {
        let mut simple_array_data = SimpleArrayData::default();

        // Move required `name` attribute into designated field
        if let Some(name) = attrs.remove("name") {
            simple_array_data.name = name;
            simple_array_data.attrs = attrs;
        } else {
            return Err(Error::InvalidInput(
                "Required \"name\" attribute not present".to_string(),
            ));
        }

        loop {
            let e = self.next_event()?;
            match e {
                Event::Start(e) => {
                    if let b"value" = e.local_name().as_ref() {
                        simple_array_data.values.push(self.read_str()?);
                    }
                }
                Event::End(e) => {
                    if e.local_name().as_ref() == b"SimpleArrayData" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }

        Ok(simple_array_data)
    }

    fn read_simple_data(
        &mut self,
        mut attrs: HashMap<String, String>,
    ) -> Result<SimpleData, Error> {
        // Move required `name` attribute into designated field
        if let Some(name) = attrs.remove("name") {
            Ok(SimpleData {
                name,
                value: self.read_str()?,
                attrs,
            })
        } else {
            Err(Error::InvalidInput(
                "Required \"name\" attribute not present".to_string(),
            ))
        }
    }

    fn read_balloon_style(
        &mut self,
        mut attrs: HashMap<String, String>,
    ) -> Result<BalloonStyle, Error> {
        let mut balloon_style = BalloonStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"bgColor" => balloon_style.bg_color = Some(self.read_str()?),
                    b"textColor" => balloon_style.text_color = self.read_str()?,
                    b"text" => balloon_style.text = Some(self.read_str()?),
                    b"displayMode" => balloon_style.display = self.read_str()? != "hide",
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"BalloonStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(balloon_style)
    }

    fn read_label_style(
        &mut self,
        mut attrs: HashMap<String, String>,
    ) -> Result<LabelStyle, Error> {
        let mut label_style = LabelStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"color" => label_style.color = self.read_str()?,
                    b"colorMode" => {
                        label_style.color_mode = self.read_str()?.parse::<ColorMode>()?;
                    }
                    b"scale" => label_style.scale = self.read_float()?,
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"LabelStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(label_style)
    }

    fn read_line_style(&mut self, mut attrs: HashMap<String, String>) -> Result<LineStyle, Error> {
        let mut line_style = LineStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"color" => line_style.color = self.read_str()?,
                    b"colorMode" => {
                        line_style.color_mode = self.read_str()?.parse::<ColorMode>()?;
                    }
                    b"width" => line_style.width = self.read_float()?,
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"LineStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(line_style)
    }

    fn read_list_style(&mut self, mut attrs: HashMap<String, String>) -> Result<ListStyle, Error> {
        let mut list_style = ListStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"bgColor" => list_style.bg_color = self.read_str()?,
                    b"maxSnippetLines" => {
                        let line_str = self.read_str()?;
                        list_style.max_snippet_lines = line_str
                            .parse::<u32>()
                            .map_err(|_| Error::NumParse(line_str))?;
                    }
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"ListStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(list_style)
    }

    fn read_poly_style(&mut self, mut attrs: HashMap<String, String>) -> Result<PolyStyle, Error> {
        let mut poly_style = PolyStyle {
            id: attrs.remove("id"),
            attrs,
            ..Default::default()
        };
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"color" => poly_style.color = self.read_str()?,
                    b"colorMode" => {
                        poly_style.color_mode = self.read_str()?.parse::<ColorMode>()?;
                    }
                    b"fill" => {
                        let fill_str = self.read_str()?;
                        poly_style.fill = fill_str != "false" && fill_str != "0"
                    }
                    b"outline" => {
                        let outline_str = self.read_str()?;
                        poly_style.outline = outline_str != "false" && outline_str != "0"
                    }
                    _ => {}
                },
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == b"PolyStyle" {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(poly_style)
    }

    fn empty_extension(start: &BytesStart<'_>) -> Result<Element, Error> {
        Ok(Element {
            name: String::from_utf8_lossy(start.name().as_ref()).into_owned(),
            attrs: Self::read_attrs(start.attributes())?,
            ..Default::default()
        })
    }

    fn read_element(
        &mut self,
        start: &BytesStart,
        mut element: Element,
        inherited_space: bool,
    ) -> Result<Element, Error> {
        let preserve_space = Self::preserve_space(&element.attrs, inherited_space);
        let extended_data = element.name == "ExtendedData";
        let mut explicit_text = false;
        loop {
            self.buf.clear();
            match self.reader.read_event_into(&mut self.buf)? {
                Event::Start(e) => {
                    let start = e.into_owned();
                    let child = Self::empty_extension(&start)?;
                    element
                        .children
                        .push(self.read_element(&start, child, preserve_space)?);
                }
                Event::Empty(e) => {
                    // Keep the existing treatment of empty ExtendedData fields.
                    if !extended_data
                        || e.name().prefix().is_some()
                        || !e.attributes_raw().is_empty()
                    {
                        element.children.push(Self::empty_extension(&e)?);
                    }
                }
                Event::Text(e) => {
                    let text = e
                        .xml10_content()
                        .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?;
                    element.append_text(&text);
                }
                Event::CData(e) => {
                    let text = e
                        .xml10_content()
                        .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?;
                    explicit_text |= !text.is_empty();
                    element.append_text(&text);
                }
                Event::GeneralRef(e) => {
                    explicit_text = true;
                    element.append_text(&Self::decode_general_ref(&e)?);
                }
                Event::End(e) if e.name() == start.name() => break,
                Event::Comment(_) | Event::PI(_) => {}
                e => return Err(Error::InvalidXmlEvent(format!("{e:?}"))),
            }
        }
        // Only literal whitespace can be formatting. References and CDATA
        // mark character data even when the decoded text looks like indentation.
        if !preserve_space && !explicit_text && element.has_only_indentation() {
            element.content = None;
            element.children.retain(|c| !c.is_text());
        }
        Ok(element)
    }

    fn read_boundary(
        &mut self,
        end_tag: &[u8],
        namespace: Option<&str>,
    ) -> Result<Vec<LinearRing<T>>, Error> {
        let mut boundary: Vec<LinearRing<T>> = Vec::new();
        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => {
                    if e.local_name().as_ref() == b"LinearRing" {
                        let attrs = self.typed_attrs(e, namespace)?;
                        boundary.push(self.read_linear_ring(attrs)?);
                    }
                }
                Event::End(ref mut e) => {
                    if e.local_name().as_ref() == end_tag {
                        break;
                    }
                }
                Event::Comment(_) => {}
                _ => break,
            }
        }
        Ok(boundary)
    }

    fn read_geom_props(&mut self, end_tag: &[u8]) -> Result<GeomProps<T>, Error> {
        let mut coords: Vec<Coord<T>> = Vec::new();
        let mut altitude_mode = types::AltitudeMode::default();
        let mut extrude = false;
        let mut tessellate = false;

        loop {
            let mut e = self.next_event()?;
            match e {
                Event::Start(ref mut e) => match e.local_name().as_ref() {
                    b"coordinates" => {
                        coords = coords_from_str(&self.read_str()?)?;
                    }
                    b"altitudeMode" => {
                        altitude_mode = types::AltitudeMode::from_str(&self.read_str()?)?
                    }
                    b"extrude" => extrude = self.read_str()? == "1",
                    b"tessellate" => tessellate = self.read_str()? == "1",
                    _ => {}
                },
                Event::End(ref mut e) if e.local_name().as_ref() == end_tag => {
                    break;
                }
                _ => {}
            }
        }

        Ok(GeomProps {
            coords,
            altitude_mode,
            extrude,
            tessellate,
        })
    }

    fn read_float_or<F: Float + FromStr>(&mut self, default: F) -> Result<F, Error> {
        let text = self.read_str()?;
        match text.trim() {
            "" => Ok(default),
            value => value.parse().map_err(|_| Error::NumParse(text)),
        }
    }

    fn read_enum_or_default<E: FromStr<Err = Error> + Default>(&mut self) -> Result<E, Error> {
        match self.read_str()?.trim() {
            "" => Ok(E::default()),
            value => value.parse(),
        }
    }

    fn read_float<F: Float + FromStr>(&mut self) -> Result<F, Error> {
        let float_str = self.read_str()?;
        float_str
            .parse::<F>()
            .map_err(|_| Error::NumParse(float_str))
    }

    fn decode_general_ref(bytes_ref: &quick_xml::events::BytesRef) -> Result<String, Error> {
        if let Some(c) = bytes_ref
            .resolve_char_ref()
            .map_err(|e| Error::InvalidXmlEvent(e.to_string()))?
        {
            return Ok(c.to_string());
        }
        let name = bytes_ref
            .decode()
            .map_err(|e| Error::InvalidXmlEvent(e.to_string()))?;
        quick_xml::escape::resolve_xml_entity(&name)
            .map(|s| s.to_string())
            .ok_or_else(|| Error::InvalidXmlEvent(format!("Unknown entity &{name};")))
    }

    fn read_str(&mut self) -> Result<String, Error> {
        let mut result = String::new();
        loop {
            let e = self.reader.read_event_into(&mut self.buf)?;
            match e {
                Event::Text(e) => result.push_str(
                    &e.xml10_content()
                        .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?,
                ),
                Event::GeneralRef(ref e) => result.push_str(&Self::decode_general_ref(e)?),
                Event::CData(e) => result.push_str(
                    &e.xml10_content()
                        .map_err(|err| Error::InvalidXmlEvent(err.to_string()))?,
                ),
                Event::Comment(_) | Event::PI(_) => {}
                Event::End(_) => break,
                e => return Err(Error::InvalidXmlEvent(format!("{e:?}"))),
            }
        }
        Ok(result)
    }

    fn read_attrs(attrs: Attributes) -> Result<HashMap<String, String>, Error> {
        let decoder = attrs.decoder();
        attrs
            .filter_map(Result::ok)
            .map(|attr| {
                let value =
                    attr.decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, decoder)?;
                Ok((
                    String::from_utf8_lossy(attr.key.into_inner()).into_owned(),
                    value.into_owned(),
                ))
            })
            .collect()
    }
}

impl<T> FromStr for Kml<T>
where
    T: CoordType + FromStr + Default,
{
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        KmlReader::<&[u8], T>::from_string(s).read()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_point() {
        let kml_str = "<Point><coordinates>1,1,1</coordinates><altitudeMode>relativeToGround</altitudeMode></Point>";
        let p: Kml = kml_str.parse().unwrap();
        assert_eq!(
            p,
            Kml::Point(Point {
                coord: Coord {
                    x: 1.,
                    y: 1.,
                    z: Some(1.)
                },
                altitude_mode: types::AltitudeMode::RelativeToGround,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_location() {
        let poly_str = r#"<Location>
            <!-- comment -->
            <longitude>39.55</longitude>
            <latitude>-118.98</latitude>
            <altitude>1223</altitude>
        </Location>"#;
        let mut r = KmlReader::from_string(poly_str);

        let p: Kml = r.read().unwrap();
        assert_eq!(
            p,
            Kml::Location(Location {
                longitude: 39.55,
                latitude: -118.98,
                altitude: 1223.,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_read_link() {
        let kml_str = r#"<Link id="Some ID">
            <!-- comment -->
            <href>/path/to/local/resource</href>
            <refreshMode>onChange</refreshMode>
            <refreshInterval>4</refreshInterval>
            <viewRefreshMode>onStop</viewRefreshMode>
            <viewRefreshTime>4</viewRefreshTime>
            <viewBoundScale>1</viewBoundScale>
            <viewFormat></viewFormat>
        </Link>"#;

        let mut attrs = HashMap::new();
        attrs.insert("id".to_string(), "Some ID".to_string());

        let l: Kml = kml_str.parse().unwrap();
        assert_eq!(
            l,
            Kml::Link(Link {
                href: Some("/path/to/local/resource".to_string()),
                refresh_mode: Some(types::RefreshMode::OnChange),
                view_refresh_mode: Some(types::ViewRefreshMode::OnStop),
                view_format: Some(String::new()),
                attrs,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_read_link_type_icon() {
        let kml_str = r#"<Icon id="Some ID">
            <!-- comment -->
            <href>/path/to/local/resource</href>
            <refreshMode>onChange</refreshMode>
            <refreshInterval>4</refreshInterval>
            <viewRefreshMode>onStop</viewRefreshMode>
            <viewRefreshTime>4</viewRefreshTime>
            <viewBoundScale>1</viewBoundScale>
            <viewFormat></viewFormat>
        </Icon>"#;

        let mut attrs = HashMap::new();
        attrs.insert("id".to_string(), "Some ID".to_string());

        let l: Kml = kml_str.parse().unwrap();
        assert_eq!(
            l,
            Kml::LinkTypeIcon(LinkTypeIcon {
                href: Some("/path/to/local/resource".to_string()),
                refresh_mode: Some(types::RefreshMode::OnChange),
                view_refresh_mode: Some(types::ViewRefreshMode::OnStop),
                view_format: Some(String::new()),
                attrs,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_read_resource_map() {
        let kml_str = r#"<ResourceMap id="ResourceMap ID">
            <Alias id="Alias ID 1">
                <!-- comment -->
                <targetHref>../images/foo1.jpg</targetHref>
                <sourceHref>in-geometry-file/foo1.jpg</sourceHref>
            </Alias>
            <Alias id="Alias ID 2">
                <targetHref>../images/foo2.jpg</targetHref>
                <sourceHref>in-geometry-file/foo2.jpg</sourceHref>
            </Alias>
        </ResourceMap>"#;

        // Expected Alias 1
        let mut alias1_attrs = HashMap::new();
        alias1_attrs.insert("id".to_string(), "Alias ID 1".to_string());

        let alias1 = Alias {
            target_href: Some("../images/foo1.jpg".to_string()),
            source_href: Some("in-geometry-file/foo1.jpg".to_string()),
            attrs: alias1_attrs,
        };

        // Expected Alias 2
        let mut alias2_attrs = HashMap::new();
        alias2_attrs.insert("id".to_string(), "Alias ID 2".to_string());

        let alias2 = Alias {
            target_href: Some("../images/foo2.jpg".to_string()),
            source_href: Some("in-geometry-file/foo2.jpg".to_string()),
            attrs: alias2_attrs,
        };

        // Expected ResourceMap
        let mut resource_map_attrs = HashMap::new();
        resource_map_attrs.insert("id".to_string(), "ResourceMap ID".to_string());

        assert_eq!(
            kml_str.parse::<Kml>().unwrap(),
            Kml::ResourceMap(ResourceMap {
                aliases: vec![alias1, alias2],
                attrs: resource_map_attrs,
            })
        );

        // Test a ResourceMap with no Aliases has `None` for its `aliases` field
        assert_eq!(
            "<ResourceMap></ResourceMap>".parse::<Kml>().unwrap(),
            Kml::ResourceMap(ResourceMap {
                aliases: Vec::new(),
                attrs: HashMap::new(),
            })
        );
    }

    #[test]
    fn test_read_alias() {
        let kml_str = r#"<Alias id="Some ID">
            <!-- comment -->
            <targetHref>../images/foo.jpg</targetHref>
            <sourceHref>in-geometry-file/foo.jpg</sourceHref>
        </Alias>"#;

        let mut attrs = HashMap::new();
        attrs.insert("id".to_string(), "Some ID".to_string());

        let a: Kml = kml_str.parse().unwrap();
        assert_eq!(
            a,
            Kml::Alias(Alias {
                target_href: Some("../images/foo.jpg".to_string()),
                source_href: Some("in-geometry-file/foo.jpg".to_string()),
                attrs,
            })
        );
    }

    #[test]
    fn test_read_kml_data() {
        let kml_str = r##"<Data name="holeNumber", uom="yd_us", anyAttribute="anySimpleType">
            <!-- comment -->
            <displayName>holeNumberDisplay</displayName>
            <value>1234</value>
            </Data>"##;
        let a: Kml = kml_str.parse().unwrap();
        assert_eq!(
            a,
            Kml::Data(Data {
                name: Some("holeNumber".to_string()),
                uom: Some("yd_us".to_string()),
                display_name: Some("holeNumberDisplay".to_string()),
                value: "1234".to_string(),
                attrs: [("anyAttribute".to_string(), "anySimpleType".to_string()),]
                    .iter()
                    .cloned()
                    .collect(),
            })
        );
    }

    #[test]
    fn test_read_kml_data_without_attrs() {
        let kml_str = r##"<Data>
            <!-- comment -->
            <displayName>holeNumberDisplay</displayName>
            <value>1234</value>
            </Data>"##;
        let a: Kml = kml_str.parse().unwrap();
        assert_eq!(
            a,
            Kml::Data(Data {
                name: None,
                uom: None,
                display_name: Some("holeNumberDisplay".to_string()),
                value: "1234".to_string(),
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_read_schema_data() {
        let kml_str = r##"<SchemaData schemaUrl="#TrailHeadTypeId">
            <SimpleData name="TrailHeadName" anyAttribute="anySimpleType">Pi in the sky</SimpleData>
            <SimpleData name="TrailLength" anyAttribute="anySimpleType">3.14159</SimpleData>
            <SimpleArrayData name="cadence" anyAttribute="anySimpleType">
                <value>86</value>
                <!-- comment -->
                <value>113</value>
                <value>113</value>
            </SimpleArrayData>
            <SimpleArrayData name="heartrate">
                <value>181</value>
            </SimpleArrayData>
        </SchemaData>"##;

        let a: Kml = kml_str.parse().unwrap();
        assert_eq!(
            a,
            Kml::SchemaData(SchemaData {
                data: vec![
                    SimpleData {
                        name: "TrailHeadName".to_string(),
                        value: "Pi in the sky".to_string(),
                        attrs: [("anyAttribute".to_string(), "anySimpleType".to_string())]
                            .iter()
                            .cloned()
                            .collect()
                    },
                    SimpleData {
                        name: "TrailLength".to_string(),
                        value: "3.14159".to_string(),
                        attrs: [("anyAttribute".to_string(), "anySimpleType".to_string())]
                            .iter()
                            .cloned()
                            .collect()
                    },
                ],
                arrays: vec![
                    SimpleArrayData {
                        name: "cadence".to_string(),
                        values: vec!["86".to_string(), "113".to_string(), "113".to_string()],
                        attrs: [("anyAttribute".to_string(), "anySimpleType".to_string())]
                            .iter()
                            .cloned()
                            .collect()
                    },
                    SimpleArrayData {
                        name: "heartrate".to_string(),
                        values: vec!["181".to_string()],
                        ..Default::default()
                    },
                ],
                attrs: [("schemaUrl".to_string(), "#TrailHeadTypeId".to_string())]
                    .iter()
                    .cloned()
                    .collect(),
            })
        );
    }

    #[test]
    fn test_parse_scale() {
        let kml_str = r#"<Scale>
            <x>1.2</x>
            <y>3.5</y>
            <!-- comment -->
            <z>2.5</z>
        </Scale>"#;
        let s: Kml = kml_str.parse().unwrap();
        assert_eq!(
            s,
            Kml::Scale(Scale {
                x: 1.2,
                y: 3.5,
                z: 2.5,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_orientation() {
        let kml_str = r#"<Orientation>
            <heading>45.01</heading>
            <tilt>-10.02</tilt>
            <roll>0.0</roll>
        </Orientation>"#;
        let l: Kml = kml_str.parse().unwrap();
        assert_eq!(
            l,
            Kml::Orientation(Orientation {
                roll: 0.,
                tilt: -10.02,
                heading: 45.01,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_line_string() {
        let kml_str = r#"<LineString>
            <coordinates>1,1 2,1 3,1</coordinates>
            <altitudeMode>relativeToGround</altitudeMode>
        </LineString>"#;
        let l: Kml = kml_str.parse().unwrap();
        assert_eq!(
            l,
            Kml::LineString(LineString {
                coords: vec![
                    Coord {
                        x: 1.,
                        y: 1.,
                        z: None
                    },
                    Coord {
                        x: 2.,
                        y: 1.,
                        z: None
                    },
                    Coord {
                        x: 3.,
                        y: 1.,
                        z: None
                    }
                ],
                altitude_mode: types::AltitudeMode::RelativeToGround,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_polygon() {
        let poly_str = r#"<Polygon>
        <outerBoundaryIs>
          <LinearRing>
            <tessellate>1</tessellate>
            <coordinates>
              -1,2,0
              -1.5,3,0
              -1.5,2,0
              -1,2,0
            </coordinates>
          </LinearRing>
        </outerBoundaryIs>
      </Polygon>"#;
        let mut r = KmlReader::from_string(poly_str);

        let p: Kml = r.read().unwrap();
        assert_eq!(
            p,
            Kml::Polygon(Polygon {
                outer: LinearRing {
                    coords: vec![
                        Coord {
                            x: -1.,
                            y: 2.,
                            z: Some(0.)
                        },
                        Coord {
                            x: -1.5,
                            y: 3.,
                            z: Some(0.)
                        },
                        Coord {
                            x: -1.5,
                            y: 2.,
                            z: Some(0.)
                        },
                        Coord {
                            x: -1.,
                            y: 2.,
                            z: Some(0.)
                        },
                    ],
                    tessellate: true,
                    ..Default::default()
                },
                inner: vec![],
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_style_map() {
        let kml_str = r#"
        <StyleMap id="id" test="test">
        </StyleMap>
        "#;
        let s: Kml = kml_str.parse().unwrap();
        assert_eq!(
            s,
            Kml::StyleMap(StyleMap {
                id: Some("id".to_string()),
                attrs: HashMap::from([("test".to_string(), "test".to_string())]),
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_kml_document_default() {
        let kml_str ="<Point><coordinates>1,1,1</coordinates></Point><LineString><coordinates>1,1 2,1</coordinates></LineString>";
        let d: Kml = kml_str.parse().unwrap();

        assert!(matches!(d, Kml::KmlDocument(_)));
        let doc: Option<KmlDocument> = match d {
            Kml::KmlDocument(d) => Some(d),
            _ => None,
        };

        assert!(doc.unwrap().elements.iter().all(|e| match e {
            Kml::Point(p) =>
                *p == Point {
                    coord: Coord {
                        x: 1.,
                        y: 1.,
                        z: Some(1.)
                    },
                    ..Default::default()
                },
            Kml::LineString(l) =>
                *l == LineString {
                    coords: vec![
                        Coord {
                            x: 1.,
                            y: 1.,
                            z: None
                        },
                        Coord {
                            x: 2.,
                            y: 1.,
                            z: None
                        },
                    ],
                    ..Default::default()
                },
            _ => false,
        }))
    }

    #[test]
    fn test_parse_kml_document_version() {
        let xmlns = "xmlns".to_string();
        let xmlns_kml = "xmlns:kml".to_string();
        let xmlns_v2_2 = "http://www.opengis.net/kml/2.2".to_string();
        let xmlns_v2_3 = "http://www.opengis.net/kml/2.3".to_string();
        let kml_str_v2_2 = format!(
            r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <kml {xmlns}="{xmlns_v2_2}">
        </kml>
        "#
        );
        let kml_str_v2_3 = format!(
            r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <kml {xmlns}="{xmlns_v2_3}">
        </kml>
        "#
        );
        let kml_str_v2_2_xmlns_kml = format!(
            r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <kml {xmlns_kml}="{xmlns_v2_2}">
        </kml>
        "#
        );
        let kml_str_v2_3_xmlns_kml = format!(
            r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <kml {xmlns_kml}="{xmlns_v2_3}">
        </kml>
        "#
        );
        let kml_str_v_unknown = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <kml>
        </kml>
        "#;

        assert_eq!(
            Kml::<f64>::from_str(&kml_str_v2_2).unwrap(),
            Kml::KmlDocument(KmlDocument {
                version: KmlVersion::V22,
                attrs: HashMap::from([(xmlns.clone(), xmlns_v2_2.clone())]),
                ..Default::default()
            })
        );
        assert_eq!(
            Kml::<f64>::from_str(&kml_str_v2_3).unwrap(),
            Kml::KmlDocument(KmlDocument {
                version: KmlVersion::V23,
                attrs: HashMap::from([(xmlns, xmlns_v2_3.clone())]),
                ..Default::default()
            })
        );
        assert_eq!(
            Kml::<f64>::from_str(&kml_str_v2_2_xmlns_kml).unwrap(),
            Kml::KmlDocument(KmlDocument {
                version: KmlVersion::V22,
                attrs: HashMap::from([(xmlns_kml.clone(), xmlns_v2_2)]),
                ..Default::default()
            })
        );
        assert_eq!(
            Kml::<f64>::from_str(&kml_str_v2_3_xmlns_kml).unwrap(),
            Kml::KmlDocument(KmlDocument {
                version: KmlVersion::V23,
                attrs: HashMap::from([(xmlns_kml, xmlns_v2_3)]),
                ..Default::default()
            })
        );
        assert_eq!(
            Kml::<f64>::from_str(kml_str_v_unknown).unwrap(),
            Kml::KmlDocument(KmlDocument {
                version: KmlVersion::Unknown,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_read_str_lossy() {
        let kml_str = r#"
            <Placemark>
            <name><![CDATA[Test & Test]]></name>
            <description>1¼ miles</description>
            <styleUrl>#foo</styleUrl>
            <Point>
            <coordinates>
                -1.0,1.0,0
            </coordinates>
            </Point>
        </Placemark>"#;
        let p: Kml = kml_str.parse().unwrap();
        assert!(matches!(p, Kml::Placemark(_)));
        let placemark: Placemark = match p {
            Kml::Placemark(p) => Some(p),
            _ => None,
        }
        .unwrap();
        assert_eq!(placemark.name, Some("Test & Test".to_string()));
        assert_eq!(placemark.description, Some("1¼ miles".to_string()));
        assert_eq!(placemark.style_url, Some("#foo".to_string()));
    }

    #[test]
    fn test_read_str_with_entities() {
        // Regression test for quick-xml >= 0.38, which reports entity/character
        // references as their own `Event::GeneralRef` instead of inlining them
        // into `Event::Text`. A single logical text run can therefore arrive as
        // several Text/GeneralRef events that must be stitched back together.
        let kml_str = r#"
            <Placemark>
            <name>AT&amp;T &lt;Tower&gt; &#65; &#x42;</name>
            <description>line one
          &amp;
          line two</description>
            <Point>
            <coordinates>-1.0,1.0,0</coordinates>
            </Point>
        </Placemark>"#;
        let p: Kml = kml_str.parse().unwrap();
        let placemark: Placemark = match p {
            Kml::Placemark(p) => p,
            _ => panic!("expected Placemark"),
        };
        assert_eq!(placemark.name, Some("AT&T <Tower> A B".to_string()));
        // Whitespace between the entity and the surrounding text (here, the
        // newline + indentation on either side of `&amp;`) must survive --
        // it's significant content, not insignificant inter-tag indentation.
        assert_eq!(
            placemark.description,
            Some("line one\n          &\n          line two".to_string())
        );
    }

    #[test]
    fn test_parse_sibling_folders() {
        let kml_str = r#"
    <Folder>
        <name>Folder 1</name>
        <description>Folder 1 description</description>
    </Folder>
    <Folder>
        <name>Folder 2</name>
        <description>Folder 2 description</description>
    </Folder>
    "#;
        let f: Kml = kml_str.parse().unwrap();
        assert!(matches!(f, Kml::KmlDocument(_)));

        let doc: Option<KmlDocument> = match f {
            Kml::KmlDocument(d) => Some(d),
            _ => None,
        };
        let doc = doc.unwrap();

        assert_eq!(doc.elements.len(), 2);
        assert!(doc.elements.iter().all(|e| matches!(
            e,
            Kml::Folder(Folder {
                name: Some(_),
                description: Some(_),
                style_url: None,
                attrs: _,
                elements: _,
            })
        )));
    }

    #[test]
    fn test_parse_folder_content() {
        let kml_str = r#"
    <Folder>
        <Placemark></Placemark>
        <name>Folder 1</name>
        <description>Folder 1 description</description>
    </Folder>
    "#;
        let f: Kml = kml_str.parse().unwrap();
        assert_eq!(
            f,
            Kml::Folder(Folder {
                name: Some("Folder 1".to_string()),
                description: Some("Folder 1 description".to_string()),
                elements: vec![Kml::Placemark(Placemark {
                    ..Default::default()
                })],
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_placemark_children_with_empty_field() {
        let kml_str = r#"
            <Placemark>
            <name>Test Placemark</name>
            <ExtendedData>
                <CustomField>CustomValue</CustomField>
                <EmptyField/>
                <AnotherCustomField>CustomValue2</AnotherCustomField>
            </ExtendedData>
            </Placemark>
        "#;
        let f: Kml = kml_str.parse().unwrap();
        assert_eq!(
            f,
            Kml::Placemark(Placemark {
                name: Some("Test Placemark".to_string()),
                children: vec![Element {
                    name: "ExtendedData".to_string(),
                    children: vec![
                        Element {
                            name: "CustomField".to_string(),
                            content: Some("CustomValue".to_string()),
                            ..Default::default()
                        },
                        Element {
                            name: "AnotherCustomField".to_string(),
                            content: Some("CustomValue2".to_string()),
                            ..Default::default()
                        }
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_doc_with_sibling_folders() {
        let kml_str = r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <kml xmlns="http://www.opengis.net/kml/2.2">
    <Document>
    <Folder>
        <name>Folder 1</name>
        <styleUrl>#foo</styleUrl>
    </Folder>
    <Folder>
        <name>Folder 2</name>
        <styleUrl>#foo</styleUrl>
    </Folder>
    </Document>
    </kml>
    "#;
        let f: Kml = kml_str.parse().unwrap();
        assert!(matches!(f, Kml::KmlDocument(_)));

        let elements: Option<Vec<Kml<_>>> = match f {
            Kml::KmlDocument(d) => match &d.elements[0] {
                Kml::Document { attrs: _, elements } => Some(elements.to_vec()),
                _ => None,
            },
            _ => None,
        };

        let elements = elements.unwrap();
        assert_eq!(elements.len(), 2);
        assert!(elements.iter().all(|e| matches!(
            e,
            Kml::Folder(Folder {
                name: Some(_),
                description: None,
                style_url: Some(_),
                attrs: _,
                elements: _,
            })
        )));
    }

    #[test]
    fn test_parse() {
        let kml_str = include_str!("../tests/fixtures/sample.kml");

        assert!(matches!(
            Kml::<f64>::from_str(kml_str).unwrap(),
            Kml::KmlDocument(_)
        ))
    }

    #[test]
    fn test_parse_style_merging() {
        let kml_str = include_str!("../tests/fixtures/style-merging.kml");

        assert!(matches!(
            Kml::<f64>::from_str(kml_str).unwrap(),
            Kml::KmlDocument(_)
        ));
    }

    #[test]
    fn test_parse_empty_coordinates() {
        let kml_str = r#"
        <LineString>
            <altitudeMode>absolute</altitudeMode>
            <coordinates />
        </LineString>
        "#;

        assert_eq!(
            Kml::<f64>::from_str(kml_str).unwrap(),
            Kml::LineString(LineString {
                coords: vec![],
                altitude_mode: types::AltitudeMode::Absolute,
                ..Default::default()
            })
        );
    }

    #[test]
    fn test_parse_point_without_coordinates() {
        for kml_str in [
            "<Point></Point>",
            "<Point><coordinates /></Point>",
            "<Point><coordinates> </coordinates></Point>",
            "<Placemark><Point><altitudeMode>absolute</altitudeMode></Point></Placemark>",
        ] {
            assert!(
                matches!(
                    Kml::<f64>::from_str(kml_str),
                    Err(Error::InvalidGeometry(_))
                ),
                "{kml_str}"
            );
        }
    }
}
