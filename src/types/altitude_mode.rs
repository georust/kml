use std::fmt;
use std::str::FromStr;

use crate::errors::Error;

/// `kml:altitudeMode`, [9.20](http://docs.opengeospatial.org/is/12-007r2/12-007r2.html#322) in the
/// KML specification
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum AltitudeMode {
    #[default]
    ClampToGround,
    RelativeToGround,
    Absolute,
}

impl FromStr for AltitudeMode {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "clampToGround" => Ok(Self::ClampToGround),
            "relativeToGround" => Ok(Self::RelativeToGround),
            "absolute" => Ok(Self::Absolute),
            v => Err(Error::InvalidAltitudeMode(v.to_string())),
        }
    }
}

impl fmt::Display for AltitudeMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Self::ClampToGround => "clampToGround",
                Self::RelativeToGround => "relativeToGround",
                Self::Absolute => "absolute",
            }
        )
    }
}

/// `kml:seaFloorAltitudeMode` in KML 2.3, section 9.21.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SeaFloorAltitudeMode {
    ClampToSeaFloor,
    RelativeToSeaFloor,
}

impl FromStr for SeaFloorAltitudeMode {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "clampToSeaFloor" => Ok(Self::ClampToSeaFloor),
            "relativeToSeaFloor" => Ok(Self::RelativeToSeaFloor),
            v => Err(Error::InvalidAltitudeMode(v.to_string())),
        }
    }
}

impl fmt::Display for SeaFloorAltitudeMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::ClampToSeaFloor => "clampToSeaFloor",
            Self::RelativeToSeaFloor => "relativeToSeaFloor",
        })
    }
}
