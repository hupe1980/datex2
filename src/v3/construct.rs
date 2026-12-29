//! Short ways to build the small values that every publication needs many of.

use super::common::{Reference, VersionedReference};
use super::location_referencing::{LocationExtensionType, LocationReference, PointCoordinates};
use crate::error::WarningKind;
use crate::json::JsonReader;

impl Reference {
    /// A reference to the object with this id.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
        }
    }
}

impl VersionedReference {
    /// A reference to one version of the object with this id.
    ///
    /// ```
    /// use datex2::v3::common::VersionedReference;
    /// let site = VersionedReference::new("SITE-1", "3");
    /// assert_eq!(site.id.as_deref(), Some("SITE-1"));
    /// ```
    pub fn new(id: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            version: Some(version.into()),
        }
    }
}

impl PointCoordinates {
    /// A point in degrees, latitude first.
    ///
    /// ```
    /// use datex2::v3::location_referencing::PointCoordinates;
    /// let berlin = PointCoordinates::new(52.520008, 13.404954);
    /// assert_eq!(berlin.latitude, Some(52.520008));
    /// ```
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude: Some(latitude),
            longitude: Some(longitude),
            ..Self::default()
        }
    }
}

impl LocationReference {
    /// The extension that holds the address, for the kinds that have one.
    fn location_extension(&mut self) -> Option<&mut Option<Box<LocationExtensionType>>> {
        match self {
            Self::PointLocation(v) => Some(&mut v.location_extension),
            Self::PointLocationForParking(v) => Some(&mut v.location_extension),
            Self::LinearLocation(v) => Some(&mut v.location_extension),
            Self::SingleRoadLinearLocation(v) => Some(&mut v.location_extension),
            Self::AreaLocation(v) => Some(&mut v.location_extension),
            _ => None,
        }
    }

    /// Joins several locations in one JSON wrapper, where the schemas allow one. Finland's charging
    /// feed puts the coordinates in a point and the address in an area beside it. The first
    /// location stays; it takes over the extension with the address if it has none.
    pub(crate) fn join(
        first: Option<Self>,
        later: Option<Self>,
        r: &mut JsonReader<'_>,
    ) -> Option<Self> {
        let (mut first, mut later) = match (first, later) {
            (Some(first), Some(later)) => (first, later),
            // The other one could not be read and was reported.
            (first, later) => return first.or(later),
        };
        let extension = later.location_extension().and_then(Option::take);
        let detail = match (first.location_extension(), extension) {
            (Some(slot @ None), Some(extension)) => {
                *slot = Some(extension);
                "the later one's address was kept, its position dropped"
            }
            _ => "the later one was dropped",
        };
        r.warn(WarningKind::Joined, detail.to_owned());
        Some(first)
    }
}
