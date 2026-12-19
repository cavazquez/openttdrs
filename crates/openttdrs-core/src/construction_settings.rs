//! Ajustes de construcción que afectan la representación del mapa.

/// Lado de circulación de vehículos de carretera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadVehicleDrivingSide {
    #[default]
    Left,
    Right,
}

/// Política de lado para señales ferroviarias (`TrainSignalSide` de `OpenTTD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainSignalSide {
    Left,
    #[default]
    RoadVehicleDrivingSide,
    Right,
}

/// Política de crecimiento y propagación de árboles extra
/// (`construction.extra_tree_placement` de `OpenTTD`).
///
/// No es una preferencia puramente visual: cambia los callbacks de
/// `TileLoop_Trees` y el consumo del RNG global de `OnTick_Trees`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub enum ExtraTreePlacement {
    /// Los árboles existentes crecen, pero no se propagan.
    NoSpread = 0,
    /// Sólo se propagan dentro de la selva tropical.
    SpreadRainforest = 1,
    /// Crecimiento y propagación sin restricciones adicionales.
    #[default]
    SpreadAll = 2,
    /// No crecen ni se propagan.
    NoGrowthNoSpread = 3,
}

impl ExtraTreePlacement {
    /// Decodifica el valor `SLE_UINT8` del setting nativo.
    #[must_use]
    pub const fn from_openttd(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::NoSpread),
            1 => Some(Self::SpreadRainforest),
            2 => Some(Self::SpreadAll),
            3 => Some(Self::NoGrowthNoSpread),
            _ => None,
        }
    }

    /// `TileLoop_Trees` puede avanzar etapas de crecimiento.
    #[must_use]
    pub const fn allows_growth(self) -> bool {
        !matches!(self, Self::NoGrowthNoSpread)
    }

    /// `OnTick_Trees` puede intentar plantar árboles aleatorios.
    #[must_use]
    pub const fn allows_extra_planting(self) -> bool {
        !matches!(self, Self::NoSpread | Self::NoGrowthNoSpread)
    }
}

/// Ajustes persistentes de construcción/conducción.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct ConstructionSettings {
    /// Altura máxima de mapa (`construction.map_height_limit`).
    ///
    /// El valor `0` conserva el modo automático de `OpenTTD`; al crear el
    /// mundo, `GenerateWorld` lo reemplaza por la estimación TGP + 15 (como
    /// mínimo 30) antes de generar industrias y árboles. Mantener el valor
    /// crudo permite reemitir el setting sin perder la preferencia de una
    /// partida nueva; la resolución dependiente del relieve vive en
    /// `world_gen::effective_new_game_map_height_limit`.
    #[serde(default)]
    pub map_height_limit: u8,
    /// Distancia máxima de refinerías al borde en un mapa de hasta 256×256
    /// (`game_creation.oil_refinery_limit`). Se escala por eje en mapas
    /// mayores. El rango nativo es `12..=128`, con default `32`.
    #[serde(default = "default_oil_refinery_limit")]
    pub oil_refinery_limit: u8,
    #[serde(default)]
    pub train_signal_side: TrainSignalSide,
    #[serde(default)]
    pub road_vehicle_driving_side: RoadVehicleDrivingSide,
    /// Bordes libres del mapa (`construction.freeform_edges`).
    ///
    /// `OpenTTD` lo habilita por defecto: las teselas `Void` se dibujan como
    /// terreno desnudo con la paleta negra, no como agua infinita.
    #[serde(default = "default_freeform_edges")]
    pub freeform_edges: bool,
    /// Política de crecimiento y propagación de árboles extra.
    #[serde(default)]
    pub extra_tree_placement: ExtraTreePlacement,
    /// Permite unir una parte nueva a una estación no adyacente
    /// (`station.distant_join_stations`).
    ///
    /// `OpenTTD` lo habilita por defecto desde `SLV_106`. El comando reducido
    /// `JoinStations` lo consulta antes de fusionar dos estaciones existentes.
    #[serde(default = "default_distant_join_stations")]
    pub distant_join_stations: bool,
    /// Aplica el límite de velocidad declarado por cada vagón
    /// (`vehicle.wagon_speed_limits`).
    ///
    /// `OpenTTD` lo habilita por defecto. Cuando se desactiva, la velocidad
    /// máxima del consist no queda limitada por unidades que sean vagones.
    #[serde(default = "default_wagon_speed_limits")]
    pub wagon_speed_limits: bool,
    /// Desactiva la red eléctrica vanilla (`vehicle.disable_elrails`).
    ///
    /// Al activarlo, las locomotoras eléctricas se consideran aptas para rail
    /// normal y una conversión Electric → Rail no necesita cambiar la tesela.
    #[serde(default)]
    pub disable_elrails: bool,
    /// Divisor de velocidad de aeronaves (`vehicle.plane_speed`).
    ///
    /// `OpenTTD` admite `1..=4` y usa `4` por defecto. El ajuste reduce la
    /// distancia recorrida por tick; los valores fuera de rango se normalizan
    /// al leer o escribir PATS.
    #[serde(default = "default_plane_speed")]
    pub plane_speed: u8,
    /// Apply `NewGRF` range limits when checking aircraft routes.
    #[serde(default = "default_aircraft_range")]
    pub aircraft_range: bool,
    /// Nivel de accidentes de aeronaves (`vehicle.plane_crashes`).
    ///
    /// `0` desactiva los accidentes aleatorios, `1` usa la probabilidad
    /// reducida y `2` la normal de `OpenTTD`.
    #[serde(default = "default_plane_crashes")]
    pub plane_crashes: u8,
}

const fn default_freeform_edges() -> bool {
    true
}

const fn default_oil_refinery_limit() -> u8 {
    32
}

const fn default_distant_join_stations() -> bool {
    true
}

const fn default_wagon_speed_limits() -> bool {
    true
}

const fn default_plane_crashes() -> u8 {
    2
}

const fn default_aircraft_range() -> bool {
    true
}

const fn default_plane_speed() -> u8 {
    4
}

impl Default for ConstructionSettings {
    fn default() -> Self {
        Self {
            map_height_limit: 0,
            oil_refinery_limit: default_oil_refinery_limit(),
            train_signal_side: TrainSignalSide::default(),
            road_vehicle_driving_side: RoadVehicleDrivingSide::default(),
            freeform_edges: default_freeform_edges(),
            extra_tree_placement: ExtraTreePlacement::default(),
            distant_join_stations: default_distant_join_stations(),
            wagon_speed_limits: default_wagon_speed_limits(),
            disable_elrails: false,
            plane_speed: default_plane_speed(),
            aircraft_range: default_aircraft_range(),
            plane_crashes: default_plane_crashes(),
        }
    }
}

impl ConstructionSettings {
    /// Límite efectivo para un estado genérico sin configuración de relieve.
    ///
    /// Un save ya cargado conserva el valor resuelto por `GenerateWorld`.
    /// Las partidas nuevas deben usar
    /// `world_gen::effective_new_game_map_height_limit`, que incorpora la
    /// estimación TGP del tamaño y relieve elegidos.
    #[must_use]
    pub const fn effective_map_height_limit(self) -> u8 {
        if self.map_height_limit == 0 {
            30
        } else {
            self.map_height_limit
        }
    }

    /// `true` si los vehículos de carretera circulan por la derecha.
    #[must_use]
    pub const fn road_drive_on_right(self) -> bool {
        matches!(
            self.road_vehicle_driving_side,
            RoadVehicleDrivingSide::Right
        )
    }

    /// Resuelve el modo relativo al lado de circulación.
    #[must_use]
    pub const fn signals_on_right(self) -> bool {
        match self.train_signal_side {
            TrainSignalSide::Left => false,
            TrainSignalSide::Right => true,
            TrainSignalSide::RoadVehicleDrivingSide => self.road_drive_on_right(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_side_can_follow_road_driving_side() {
        let mut settings = ConstructionSettings::default();
        assert!(!settings.signals_on_right());
        settings.road_vehicle_driving_side = RoadVehicleDrivingSide::Right;
        assert!(settings.signals_on_right());
        settings.train_signal_side = TrainSignalSide::Left;
        assert!(!settings.signals_on_right());
    }

    #[test]
    fn road_drive_on_right_tracks_setting() {
        let mut settings = ConstructionSettings::default();
        assert!(!settings.road_drive_on_right());
        settings.road_vehicle_driving_side = RoadVehicleDrivingSide::Right;
        assert!(settings.road_drive_on_right());
    }

    #[test]
    fn freeform_edges_follow_openttd_default() {
        assert!(ConstructionSettings::default().freeform_edges);
    }

    #[test]
    fn extra_tree_placement_uses_native_default_and_codes() {
        assert_eq!(
            ConstructionSettings::default().extra_tree_placement,
            ExtraTreePlacement::SpreadAll
        );
        assert_eq!(
            ExtraTreePlacement::from_openttd(1),
            Some(ExtraTreePlacement::SpreadRainforest)
        );
        assert_eq!(ExtraTreePlacement::from_openttd(4), None);
    }

    #[test]
    fn distant_join_stations_follows_openttd_default() {
        assert!(ConstructionSettings::default().distant_join_stations);
    }

    #[test]
    fn wagon_speed_limits_follows_openttd_default() {
        assert!(ConstructionSettings::default().wagon_speed_limits);
    }

    #[test]
    fn disable_elrails_is_off_by_default() {
        assert!(!ConstructionSettings::default().disable_elrails);
    }

    #[test]
    fn plane_speed_uses_openttd_default() {
        assert_eq!(ConstructionSettings::default().plane_speed, 4);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn oil_refinery_limit_survives_json_and_defaults_for_old_settings() {
        let settings = ConstructionSettings {
            oil_refinery_limit: 48,
            ..ConstructionSettings::default()
        };
        let mut json = serde_json::to_value(settings).expect("settings JSON");
        assert_eq!(
            serde_json::from_value::<ConstructionSettings>(json.clone())
                .expect("settings round-trip")
                .oil_refinery_limit,
            48
        );
        json.as_object_mut()
            .expect("settings object")
            .remove("oil_refinery_limit");
        assert_eq!(
            serde_json::from_value::<ConstructionSettings>(json)
                .expect("older settings")
                .oil_refinery_limit,
            32
        );
    }

    #[test]
    fn plane_crashes_uses_openttd_default() {
        assert_eq!(ConstructionSettings::default().plane_crashes, 2);
    }

    #[test]
    fn automatic_map_height_resolves_to_openttd_minimum() {
        assert_eq!(ConstructionSettings::default().map_height_limit, 0);
        assert_eq!(
            ConstructionSettings::default().effective_map_height_limit(),
            30
        );

        let settings = ConstructionSettings {
            map_height_limit: 75,
            ..ConstructionSettings::default()
        };
        assert_eq!(settings.effective_map_height_limit(), 75);
    }
}
