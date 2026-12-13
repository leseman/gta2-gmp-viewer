//! GTA2 `ZONE` type catalogue shared by menus and rendering.

/// Number of `gmp_zone_type` values (0 through 20).
pub const ZONE_TYPE_COUNT: usize = 21;

/// Zone type used for GTA1 `nav_data` area names.
pub const GTA1_NAV_ZONE_TYPE: u8 = 1;

/// Whether a GTA2 zone type is applicable to the loaded map format.
///
/// GTA1 `.CMP` maps only carry `nav_data` sectors, which the converter maps
/// to GTA2 navigation zones (type 1). All other GTA2 zone types have no
/// counterpart in GTA1 and are hidden from the Zones menu.
pub fn zone_type_applicable(zone_type: u8, is_gta1: bool) -> bool {
    !is_gta1 || zone_type == GTA1_NAV_ZONE_TYPE
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneTypeInfo {
    pub id: u8,
    pub label: &'static str,
}

/// Every valid GTA2 map zone type. Unused and reserved entries remain listed
/// so checked types are not silently omitted; empty maps simply show nothing.
pub const ZONE_TYPES: [ZoneTypeInfo; ZONE_TYPE_COUNT] = [
    ZoneTypeInfo {
        id: 0,
        label: "General purpose",
    },
    ZoneTypeInfo {
        id: 1,
        label: "Navigation",
    },
    ZoneTypeInfo {
        id: 2,
        label: "Traffic light",
    },
    ZoneTypeInfo {
        id: 3,
        label: "Unused (3)",
    },
    ZoneTypeInfo {
        id: 4,
        label: "Unused (4)",
    },
    ZoneTypeInfo {
        id: 5,
        label: "Arrow blocker",
    },
    ZoneTypeInfo {
        id: 6,
        label: "Railway station (platform)",
    },
    ZoneTypeInfo {
        id: 7,
        label: "Bus stop (pavement)",
    },
    ZoneTypeInfo {
        id: 8,
        label: "General trigger",
    },
    ZoneTypeInfo {
        id: 9,
        label: "Unused (9)",
    },
    ZoneTypeInfo {
        id: 10,
        label: "Information",
    },
    ZoneTypeInfo {
        id: 11,
        label: "Railway station entry point",
    },
    ZoneTypeInfo {
        id: 12,
        label: "Railway station exit point",
    },
    ZoneTypeInfo {
        id: 13,
        label: "Railway stop point",
    },
    ZoneTypeInfo {
        id: 14,
        label: "Gang",
    },
    ZoneTypeInfo {
        id: 15,
        label: "Local navigation",
    },
    ZoneTypeInfo {
        id: 16,
        label: "Restart",
    },
    ZoneTypeInfo {
        id: 17,
        label: "Unused (17)",
    },
    ZoneTypeInfo {
        id: 18,
        label: "Unused (18)",
    },
    ZoneTypeInfo {
        id: 19,
        label: "Unused (19)",
    },
    ZoneTypeInfo {
        id: 20,
        label: "Arrest restart",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gta2_zone_type_is_listed_in_id_order() {
        for (index, zone_type) in ZONE_TYPES.iter().enumerate() {
            assert_eq!(usize::from(zone_type.id), index);
            assert!(!zone_type.label.is_empty());
        }
        assert_eq!(ZONE_TYPES.len(), ZONE_TYPE_COUNT);
    }

    #[test]
    fn gta2_maps_show_all_zone_types() {
        for zone_type in ZONE_TYPES {
            assert!(
                zone_type_applicable(zone_type.id, false),
                "GTA2 should show zone type {}",
                zone_type.id
            );
        }
    }

    #[test]
    fn gta1_maps_only_show_navigation_zones() {
        let applicable: Vec<u8> = ZONE_TYPES
            .iter()
            .map(|zt| zt.id)
            .filter(|id| zone_type_applicable(*id, true))
            .collect();
        assert_eq!(applicable, vec![GTA1_NAV_ZONE_TYPE]);
    }
}
