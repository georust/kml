//! Module for converting KML geometry elements to and from `geo-types` primitives
//!
//! A KML `Model` refers to an external 3D asset. Collection conversions skip
//! models and retain the other geometries, including nested collections.
//! Converting a single `Geometry::Model` to a `geo_types::Geometry` returns an error.
//! Unsupported geometries such as a manually constructed `Geometry::Element`
//! propagate a conversion error even inside a document or folder.
//!
//! # Example
//!
//! ```
//! use kml::types::Coord;
//! use geo_types;
//!
//! let kml_coord = Coord::new(1.0, 1.0, None);
//! let geo_coord = geo_types::Coord::from(kml_coord);
//! let kml_coord: Coord = Coord::from(geo_coord);
//! ```
use std::convert::TryFrom;

use crate::errors::Error;
use crate::types::{
    Coord, CoordType, Folder, Geometry, Kml, KmlDocument, LineString, LinearRing, MultiGeometry,
    Point, Polygon,
};

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Coordinate<T>> for Coord<T>
where
    T: CoordType,
{
    fn from(val: geo_types::Coordinate<T>) -> Coord<T> {
        Coord::from((val.x, val.y))
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<Coord<T>> for geo_types::Coordinate<T>
where
    T: CoordType,
{
    fn from(val: Coord<T>) -> geo_types::Coordinate<T> {
        geo_types::Coordinate::from((val.x, val.y))
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Point<T>> for Point<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Point<T>) -> Point<T> {
        Point::from(Coord::from(val.0))
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<Point<T>> for geo_types::Point<T>
where
    T: CoordType,
{
    fn from(val: Point<T>) -> geo_types::Point<T> {
        geo_types::Point::from(geo_types::Coordinate::from(val.coord))
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Line<T>> for LineString<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Line<T>) -> LineString<T> {
        LineString::from(vec![Coord::from(val.start), Coord::from(val.end)])
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::LineString<T>> for LineString<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::LineString<T>) -> LineString<T> {
        LineString::from(
            val.0
                .into_iter()
                .map(Coord::from)
                .collect::<Vec<Coord<T>>>(),
        )
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<LineString<T>> for geo_types::LineString<T>
where
    T: CoordType,
{
    fn from(val: LineString<T>) -> geo_types::LineString<T> {
        geo_types::LineString(
            val.coords
                .into_iter()
                .map(geo_types::Coordinate::from)
                .collect(),
        )
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::LineString<T>> for LinearRing<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::LineString<T>) -> LinearRing<T> {
        LinearRing::from(
            val.0
                .into_iter()
                .map(Coord::from)
                .collect::<Vec<Coord<T>>>(),
        )
    }
}

#[allow(deprecated)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<LinearRing<T>> for geo_types::LineString<T>
where
    T: CoordType,
{
    fn from(val: LinearRing<T>) -> geo_types::LineString<T> {
        geo_types::LineString(
            val.coords
                .into_iter()
                .map(geo_types::Coordinate::from)
                .collect(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Polygon<T>> for Polygon<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Polygon<T>) -> Polygon<T> {
        let (outer, inner) = val.into_inner();
        Polygon::new(
            LinearRing::from(outer),
            inner
                .into_iter()
                .map(LinearRing::from)
                .collect::<Vec<LinearRing<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Rect<T>> for Polygon<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Rect<T>) -> Polygon<T> {
        Polygon::from(val.to_polygon())
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Triangle<T>> for Polygon<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Triangle<T>) -> Polygon<T> {
        Polygon::from(val.to_polygon())
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<Polygon<T>> for geo_types::Polygon<T>
where
    T: CoordType,
{
    fn from(val: Polygon<T>) -> geo_types::Polygon<T> {
        geo_types::Polygon::new(
            geo_types::LineString::from(val.outer),
            val.inner
                .into_iter()
                .map(geo_types::LineString::from)
                .collect::<Vec<geo_types::LineString<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::MultiPoint<T>> for MultiGeometry<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::MultiPoint<T>) -> MultiGeometry<T> {
        MultiGeometry::new(
            val.into_iter()
                .map(|p| Geometry::Point(Point::from(p)))
                .collect::<Vec<Geometry<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::MultiLineString<T>> for MultiGeometry<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::MultiLineString<T>) -> MultiGeometry<T> {
        MultiGeometry::new(
            val.into_iter()
                .map(|l| Geometry::LineString(LineString::from(l)))
                .collect::<Vec<Geometry<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::MultiPolygon<T>> for MultiGeometry<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::MultiPolygon<T>) -> MultiGeometry<T> {
        MultiGeometry::new(
            val.into_iter()
                .map(|p| Geometry::Polygon(Polygon::from(p)))
                .collect::<Vec<Geometry<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::GeometryCollection<T>> for MultiGeometry<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::GeometryCollection<T>) -> MultiGeometry<T> {
        MultiGeometry::new(
            val.into_iter()
                .map(Geometry::from)
                .collect::<Vec<Geometry<T>>>(),
        )
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> TryFrom<MultiGeometry<T>> for geo_types::GeometryCollection<T>
where
    T: CoordType,
{
    type Error = Error;

    fn try_from(val: MultiGeometry<T>) -> Result<geo_types::GeometryCollection<T>, Self::Error> {
        Ok(geo_types::GeometryCollection(
            val.geometries
                .into_iter()
                .filter(|g| !matches!(g, Geometry::Model(_)))
                .map(geo_types::Geometry::try_from)
                .collect::<Result<Vec<geo_types::Geometry<T>>, _>>()?,
        ))
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> From<geo_types::Geometry<T>> for Geometry<T>
where
    T: CoordType + Default,
{
    fn from(val: geo_types::Geometry<T>) -> Geometry<T> {
        match val {
            geo_types::Geometry::Point(p) => Geometry::Point(Point::from(p)),
            geo_types::Geometry::Line(l) => Geometry::LineString(LineString::from(l)),
            geo_types::Geometry::LineString(l) => Geometry::LineString(LineString::from(l)),
            geo_types::Geometry::Polygon(p) => Geometry::Polygon(Polygon::from(p)),
            geo_types::Geometry::MultiPoint(p) => Geometry::MultiGeometry(MultiGeometry::from(p)),
            geo_types::Geometry::MultiLineString(l) => {
                Geometry::MultiGeometry(MultiGeometry::from(l))
            }
            geo_types::Geometry::MultiPolygon(p) => Geometry::MultiGeometry(MultiGeometry::from(p)),
            geo_types::Geometry::GeometryCollection(g) => {
                Geometry::MultiGeometry(MultiGeometry::from(g))
            }
            geo_types::Geometry::Rect(r) => Geometry::Polygon(Polygon::from(r)),
            geo_types::Geometry::Triangle(t) => Geometry::Polygon(Polygon::from(t)),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> TryFrom<Geometry<T>> for geo_types::Geometry<T>
where
    T: CoordType,
{
    type Error = Error;

    fn try_from(val: Geometry<T>) -> Result<geo_types::Geometry<T>, Self::Error> {
        match val {
            Geometry::Point(p) => Ok(geo_types::Geometry::Point(geo_types::Point::from(p))),
            Geometry::LineString(l) => Ok(geo_types::Geometry::LineString(
                geo_types::LineString::from(l),
            )),
            Geometry::LinearRing(l) => Ok(geo_types::Geometry::LineString(
                geo_types::LineString::from(l),
            )),
            Geometry::Polygon(p) => Ok(geo_types::Geometry::Polygon(geo_types::Polygon::from(p))),
            Geometry::MultiGeometry(g) => Ok(geo_types::Geometry::GeometryCollection(
                geo_types::GeometryCollection::try_from(g)?,
            )),
            _ => Err(Error::InvalidGeometry("Can't convert geometry".to_string())),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> TryFrom<Kml<T>> for Vec<geo_types::Geometry<T>>
where
    T: CoordType,
{
    type Error = Error;

    fn try_from(k: Kml<T>) -> Result<Vec<geo_types::Geometry<T>>, Self::Error> {
        match k {
            Kml::KmlDocument(KmlDocument { elements, .. })
            | Kml::Document { elements, .. }
            | Kml::Folder(Folder { elements, .. }) => {
                let mut geometries = Vec::new();
                for element in elements {
                    geometries.extend(Self::try_from(element)?);
                }
                Ok(geometries)
            }
            Kml::Point(p) => Ok(vec![
                geo_types::Geometry::Point(geo_types::Point::from(p));
                1
            ]),
            Kml::LineString(l) => Ok(vec![
                geo_types::Geometry::LineString(
                    geo_types::LineString::from(l),
                );
                1
            ]),
            Kml::LinearRing(l) => Ok(vec![
                geo_types::Geometry::LineString(
                    geo_types::LineString::from(l),
                );
                1
            ]),
            Kml::Polygon(p) => Ok(vec![
                geo_types::Geometry::Polygon(geo_types::Polygon::from(
                    p
                ));
                1
            ]),
            Kml::MultiGeometry(g) => Ok(geo_types::GeometryCollection::try_from(g)?.0),
            Kml::Placemark(p) => Ok(match p.geometry {
                None | Some(Geometry::Model(_)) => vec![],
                Some(g) => vec![geo_types::Geometry::try_from(g)?],
            }),
            _ => Ok(vec![]),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
impl<T> TryFrom<Kml<T>> for geo_types::GeometryCollection<T>
where
    T: CoordType,
{
    type Error = Error;

    fn try_from(k: Kml<T>) -> Result<geo_types::GeometryCollection<T>, Self::Error> {
        Ok(geo_types::GeometryCollection(
            Vec::<geo_types::Geometry<T>>::try_from(k)?,
        ))
    }
}

/// A shortcut for producing `geo-types` [GeometryCollection](../geo_types/struct.GeometryCollection.html)
/// from valid KML input.
///
/// # Example
///
/// ```
/// use geo_types::GeometryCollection;
/// use kml::{quick_collection, Kml};
///
/// let kml_str = r#"
/// <Folder>
///   <Point>
///     <coordinates>1,1,1</coordinates>
///     <altitudeMode>relativeToGround</altitudeMode>
///   </Point>
///   <LineString>
///     <coordinates>1,1 2,1 3,1</coordinates>
///     <altitudeMode>relativeToGround</altitudeMode>
///   </LineString>
/// </Folder>"#;
/// let k: Kml<f64> = kml_str.parse().unwrap();
/// // Turn the KML string into a geo_types GeometryCollection
/// let mut collection: GeometryCollection<f64> = quick_collection(k).unwrap();
/// ```
#[deprecated(
    since = "0.8.7",
    note = "use `geo_types::GeometryCollection::try_from(&k)` instead"
)]
#[cfg_attr(docsrs, doc(cfg(feature = "geo-types")))]
pub fn quick_collection<T>(k: Kml<T>) -> Result<geo_types::GeometryCollection<T>, Error>
where
    T: CoordType,
{
    geo_types::GeometryCollection::try_from(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_propagate_unsupported_geometry_errors() {
        let group: Kml = Kml::MultiGeometry(MultiGeometry::new(vec![
            Geometry::Point(Point::new(1., 2., None)),
            Geometry::Element(Default::default()),
        ]));
        for container in [
            Kml::KmlDocument(KmlDocument {
                elements: vec![group.clone()],
                ..Default::default()
            }),
            Kml::Document {
                attrs: Default::default(),
                elements: vec![group.clone()],
            },
            Kml::Folder(Folder {
                elements: vec![group],
                ..Default::default()
            }),
        ] {
            assert!(matches!(
                geo_types::GeometryCollection::try_from(container),
                Err(Error::InvalidGeometry(_))
            ));
        }
    }

    #[test]
    fn mixed_models_preserve_sibling_geometries() {
        let source = r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Folder>
            <Placemark><MultiGeometry>
                <Point><coordinates>1,2</coordinates></Point>
                <Model><Location/><Link><href>mesh.dae</href></Link></Model>
                <MultiGeometry>
                    <Model><Location/><Link><href>other.dae</href></Link></Model>
                    <LineString><coordinates>3,4 5,6</coordinates></LineString>
                </MultiGeometry>
                <Point><coordinates>7,8</coordinates></Point>
            </MultiGeometry></Placemark>
        </Folder></Document></kml>"#;
        let doc: Kml = source.parse().unwrap();
        use geo_types::{Geometry as Geo, GeometryCollection as Collection};
        let expected = Collection(vec![Geo::GeometryCollection(Collection(vec![
            Geo::Point((1., 2.).into()),
            Geo::GeometryCollection(Collection(vec![Geo::LineString(
                vec![(3., 4.), (5., 6.)].into(),
            )])),
            Geo::Point((7., 8.).into()),
        ]))]);
        assert_eq!(Collection::try_from(doc).unwrap(), expected);
    }

    #[test]
    fn models_are_not_converted_to_location_points() {
        let model = "<Model><Location/><Link><href>mesh.dae</href></Link></Model>";
        for source in [
            model.to_owned(),
            format!("<Placemark>{model}</Placemark>"),
            format!("<MultiGeometry>{model}</MultiGeometry>"),
        ] {
            let doc: Kml = source.parse().unwrap();
            assert!(geo_types::GeometryCollection::try_from(doc)
                .unwrap()
                .0
                .is_empty());
        }
        let model: Geometry = Geometry::Model(Box::default());
        assert!(geo_types::Geometry::try_from(model).is_err());
        let other: MultiGeometry = MultiGeometry::new(vec![Geometry::Element(Default::default())]);
        assert!(geo_types::GeometryCollection::try_from(other).is_err());
    }

    #[test]
    fn test_try_from_collection() {
        let k = KmlDocument {
            elements: vec![
                Kml::Point(Point::from(Coord::from((1., 1.)))),
                Kml::Folder(Folder {
                    elements: vec![
                        Kml::LineString(LineString::from(vec![
                            Coord::from((1., 1.)),
                            Coord::from((2., 2.)),
                        ])),
                        Kml::Point(Point::from(Coord::from((3., 3.)))),
                    ],
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };

        let gc = geo_types::GeometryCollection(vec![
            geo_types::Geometry::Point(geo_types::Point::from((1., 1.))),
            geo_types::Geometry::LineString(geo_types::LineString::from(vec![(1., 1.), (2., 2.)])),
            geo_types::Geometry::Point(geo_types::Point::from((3., 3.))),
        ]);
        assert_eq!(
            geo_types::GeometryCollection::try_from(Kml::KmlDocument(k)).unwrap(),
            gc
        );
    }
}
