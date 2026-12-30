use std::collections::HashMap;

use crate::types::{
    AltitudeMode, CoordType, Link, Location, Orientation, ResourceMap, Scale, SeaFloorAltitudeMode,
};

/// A textured 3D object, [KML 10.9](https://docs.opengeospatial.org/is/12-007r2/12-007r2.html#521).
///
/// A model outside an update requires both a location and a link to the object resource.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model<T: CoordType = f64> {
    pub altitude_mode: AltitudeMode,
    pub sea_floor_altitude_mode: Option<SeaFloorAltitudeMode>,
    pub location: Location<T>,
    pub orientation: Option<Orientation<T>>,
    pub scale: Option<Scale<T>>,
    pub link: Link,
    pub resource_map: Option<ResourceMap>,
    pub attrs: HashMap<String, String>,
}

impl<T: CoordType + Default> Model<T> {
    pub fn new(location: Location<T>, link: Link) -> Self {
        Self {
            location,
            link,
            ..Default::default()
        }
    }
}
