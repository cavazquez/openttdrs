//! Parser y export mínimo de savegames de `OpenTTD` (`.sav`): contenedor
//! comprimido, chunks de mapa, estaciones (`STNN`), ciudades (`CITY`),
//! industrias (`INDY`), storages persistentes `NewGRF` (`PSAC`), vehículos
//! (`VEHS`), órdenes (`ORDL`) y dinero (`PLYR`).
//!
//! El mapa se reconstruye reutilizando el pipeline `.ottdmap` ya validado
//! (`Map::from_ottd_binary_with_extras`), generando el bloque en memoria.
//!
//! Export: [`save`] / [`save_to_bytes`] escriben mapa + `DATE` + `PLYR`
//! (ver `docs/PLANIFICACION.md`).

mod array_legacy;
mod build;
mod chunks;
mod container;
mod date;
mod economy;
mod engine;
mod entities;
mod fleet;
pub(crate) mod house_population_generated;
mod import;
mod industry_builder;
mod landscape;
mod newgrf;
mod settings;

/// Población de un `HouseID` original (`HouseSpec::population`).
#[must_use]
pub fn house_spec_population(house_id: u16) -> u16 {
    house_population_generated::HOUSE_POPULATION
        .get(usize::from(house_id))
        .copied()
        .unwrap_or(0)
}

/// Generación de correo de un `HouseID` original (`HouseSpec::mail_generation`).
#[must_use]
pub fn house_spec_mail_generation(house_id: u16) -> u16 {
    house_population_generated::HOUSE_MAIL_GENERATION
        .get(usize::from(house_id))
        .copied()
        .unwrap_or(0)
}

/// `true` si el `HouseID` original tiene footprint `Size1x1`.
#[must_use]
pub fn house_spec_is_size_1x1(house_id: u16) -> bool {
    house_population_generated::HOUSE_SIZE_1X1
        .get(usize::from(house_id))
        .copied()
        .unwrap_or(false)
}

#[cfg(test)]
mod house_spec_tests {
    use super::{house_spec_is_size_1x1, house_spec_mail_generation, house_spec_population};

    #[test]
    fn large_office_is_1x1_with_high_population() {
        assert!(house_spec_is_size_1x1(4));
        assert!(house_spec_is_size_1x1(5));
        assert_eq!(house_spec_population(4), 220);
        assert_eq!(house_spec_population(5), 220);
        assert_eq!(house_spec_mail_generation(4), 85);
    }

    #[test]
    fn hotel_multi_tile_is_not_1x1() {
        assert!(!house_spec_is_size_1x1(7));
        assert_eq!(house_spec_population(7), 140);
        assert!(!house_spec_is_size_1x1(8));
        assert_eq!(house_spec_population(8), 0);
    }
}
mod linkgraph;
mod orders;
mod orders_codec;
mod table;
pub mod write;

use crate::airport::airport_spec_tiles;
use crate::airport_class::{AirportSpecId, NEW_AIRPORT_OFFSET, airport_spec_def};
use crate::airport_fta::AirportHeading;
use crate::command::normalize_rail_trackbits_from_neighbors;
use crate::game_state::GameState;
use crate::link_graph::LinkGraphStats;
use crate::map::{Map, TileCoord, TileKind};
use crate::ottdmap_extras::OttdmapExtras;
use crate::pathfinder;
use crate::station::{Station, StopKind};
use crate::town::Town;
use crate::vehicle::{AircraftPhase, Vehicle, VehicleKind};
use std::collections::{BTreeMap, HashMap};

pub use entities::{
    SavCargoPacket, SavDepot, SavIndustry, SavIndustryAcceptedCargo, SavIndustryAcceptedHistory,
    SavIndustryProducedCargo, SavIndustryProducedHistory, SavObject, SavObjectMapping,
    SavPersistentStorage, SavRoadStopSpecMapping, SavRoadStopStationData, SavRoadStopTileData,
    SavStation, SavStationCargo, SavVehicle, SavVehicleKind, format_generated_station_name,
    resolve_sav_station_name,
};
pub(crate) use import::{apply_legacy_sav_afterload, rehydrate_sav_industries_with_catalog};
pub use import::{
    hydrate_industries_from_map_tiles, industry_group_from_gfx, industry_kind_from_gfx,
    industry_kind_from_ottd_type, industry_random_colour_from_instance, industry_spec_from_gfx,
};
pub use write::{
    EXPORT_SAVE_VERSION, REQUIRED_EXPORT_CHUNKS, SavContainer, exported_chunk_names, save,
    save_to_bytes, save_to_bytes_with, save_with,
};

/// Chunk nativo que se conserva sin interpretar al hacer round-trip de un
/// savegame. El cuerpo incluye el header gamma de tablas o el payload RIFF,
/// exactamente como aparece después de descomprimir el contenedor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavOpaqueChunk {
    pub name: [u8; 4],
    pub ch_type: u8,
    pub body: Vec<u8>,
}

/// Snapshots crudos de las tablas reconstruidas junto con la representación
/// semántica que generó el importador. Si la representación no cambia, el
/// escritor puede reutilizar el cuerpo original y conservar columnas de
/// versiones futuras de `OpenTTD`.
#[derive(Debug, Clone)]
pub(crate) struct SavTablePassthrough {
    pub(crate) dept_chunk: Option<SavOpaqueChunk>,
    pub(crate) dept_semantic_records: Vec<Vec<u8>>,
    pub(crate) vehs_chunk: Option<SavOpaqueChunk>,
    pub(crate) vehs_semantic_records: Vec<Vec<u8>>,
    pub(crate) ordl_chunk: Option<SavOpaqueChunk>,
    pub(crate) ordl_semantic_records: Vec<Vec<u8>>,
    pub(crate) stnn_chunk: Option<SavOpaqueChunk>,
    pub(crate) stnn_semantic_records: Vec<Vec<u8>>,
    pub(crate) city_chunk: Option<SavOpaqueChunk>,
    pub(crate) city_semantic_records: Vec<Vec<u8>>,
    pub(crate) indy_chunk: Option<SavOpaqueChunk>,
    pub(crate) indy_semantic_records: Vec<Vec<u8>>,
    pub(crate) ibld_chunk: Option<SavOpaqueChunk>,
    pub(crate) ibld_semantic_records: Vec<Vec<u8>>,
    pub(crate) itbl_chunk: Option<SavOpaqueChunk>,
    pub(crate) itbl_semantic_records: Vec<Vec<u8>>,
    pub(crate) pats_chunk: Option<SavOpaqueChunk>,
    pub(crate) pats_semantic_records: Vec<Vec<u8>>,
    pub(crate) ecmy_chunk: Option<SavOpaqueChunk>,
    pub(crate) ecmy_semantic_records: Vec<Vec<u8>>,
    pub(crate) capy_chunk: Option<SavOpaqueChunk>,
    pub(crate) capy_semantic_records: Vec<Vec<u8>>,
    pub(crate) plyr_chunk: Option<SavOpaqueChunk>,
    pub(crate) plyr_semantic_records: Vec<Vec<u8>>,
    pub(crate) grps_chunk: Option<SavOpaqueChunk>,
    pub(crate) grps_semantic_records: Vec<Vec<u8>>,
    pub(crate) ernw_chunk: Option<SavOpaqueChunk>,
    pub(crate) ernw_semantic_records: Vec<Vec<u8>>,
    pub(crate) lgrp_chunk: Option<SavOpaqueChunk>,
    pub(crate) lgrp_semantic_records: Vec<Vec<u8>>,
    pub(crate) ngrf_chunk: Option<SavOpaqueChunk>,
    pub(crate) ngrf_semantic_records: Vec<Vec<u8>>,
    pub(crate) date_chunk: Option<SavOpaqueChunk>,
    pub(crate) date_semantic_records: Vec<Vec<u8>>,
    pub(crate) capa_chunk: Option<SavOpaqueChunk>,
    pub(crate) capa_semantic_records: Vec<Vec<u8>>,
}

/// Chunks que el escritor reconstruye desde el modelo semántico.
///
/// Todo chunk que no aparece aquí se conserva como [`SavOpaqueChunk`]. Esto es
/// deliberadamente más amplio que una lista de features conocida: `OpenTTD`
/// agrega chunks con frecuencia (por ejemplo `VIEW`, `DEPT`, `SUBS` o
/// `GSTR`) y descartarlos rompe el round-trip aunque todavía no sepamos
/// interpretar sus campos.
const REBUILT_CHUNKS: &[[u8; 4]] = &[
    *b"MAPS", *b"MAPT", *b"MAPH", *b"MAPO", *b"MAP2", *b"M3LO", *b"M3HI", *b"MAP5", *b"MAPE",
    *b"MAP7", *b"MAP8", *b"STNN", *b"CITY", *b"INDY", *b"IBLD", *b"ITBL", *b"ORDL", *b"ORDR",
    *b"VEHS", *b"LGRP", *b"LGRJ", *b"LGRS", *b"PATS", *b"ECMY", *b"CAPY", *b"GRPS", *b"ERNW",
    *b"NGRF", *b"DATE", *b"DEPT", *b"PLYR",
];

/// Conserva los chunks nativos cuyo contenido todavía no tiene un modelo de
/// runtime. La comparación con [`REBUILT_CHUNKS`] evita reemitir una copia
/// obsoleta de `ORDR`/`PLYR`/`VEHS` junto con la tabla reconstruida, pero deja
/// pasar tanto los chunks `NewGRF` conocidos como cualquier fourcc futuro.
/// `PSAC` queda opaco hasta que el exportador dispone de filas decodificadas;
/// en ese caso se reemplaza por su representación canónica para actualizar
/// referencias `INDY.psa` sin duplicar el chunk.
fn opaque_chunks_from_chunks(chunks: &[chunks::RawChunk]) -> Vec<SavOpaqueChunk> {
    chunks
        .iter()
        .filter(|chunk| !REBUILT_CHUNKS.contains(&chunk.name))
        .map(|chunk| SavOpaqueChunk {
            name: chunk.name,
            ch_type: chunk.ch_type,
            body: chunk.body.clone(),
        })
        .collect()
}

/// Extrae el vector global `ANIT` sin reclamar que el resto de sus clases de
/// tesela ya tenga un runtime propio. Desde los saves modernos `ANIT` es una
/// tabla con un único campo vectorial `tiles`; conservar su orden es esencial
/// para los ascensores vanilla, porque `AnimateAnimatedTiles` recorre el vector
/// y cada entrada puede consumir `_random`.
pub(super) fn animated_tile_indices_from_opaque_chunks(
    chunks: &[SavOpaqueChunk],
) -> Option<Vec<u32>> {
    let anit = chunks.iter().find(|chunk| chunk.name == *b"ANIT")?;
    if anit.ch_type != chunks::CH_TABLE {
        return None;
    }
    let rows = table::parse_table_chunk(&anit.body, false).ok()?;
    Some(
        rows.into_iter()
            .flat_map(|(_, record)| {
                let Some(table::SlValue::List(entries)) = table::record_get(&record, "tiles")
                else {
                    return Vec::new();
                };
                entries
                    .iter()
                    .filter_map(|entry| entry.as_u64().and_then(|value| u32::try_from(value).ok()))
                    .collect()
            })
            .collect(),
    )
}

/// Bits `FACIL_*` de `OpenTTD`.
const FACIL_TRAIN: u8 = 0x01;
const FACIL_TRUCK_STOP: u8 = 0x02;
const FACIL_BUS_STOP: u8 = 0x04;
const FACIL_AIRPORT: u8 = 0x08;
const FACIL_DOCK: u8 = 0x10;

/// Error al cargar o guardar un `.sav`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavError {
    /// Compresión no soportada (p. ej. LZO de saves muy antiguos).
    UnsupportedCompression(String),
    /// Error al descomprimir el payload.
    Decompress(String),
    /// Formato/contenido inesperado.
    BadFormat(String),
    /// Error de E/S al escribir el archivo.
    Io(String),
    /// Valor fuera del rango del campo al guardar.
    ValueOutOfRange { field: &'static str, value: u32 },
    /// Payload descomprimido excede el límite de seguridad.
    DecompressedSizeExceeded { actual: u64, limit: u64 },
    /// Dimensiones MAPS fuera de los límites admitidos por el formato.
    InvalidMapDimensions { width: u64, height: u64 },
    /// No se pudo reservar memoria para una estructura de tamaño ya validado.
    AllocationFailed {
        context: &'static str,
        requested: usize,
    },
}

impl std::fmt::Display for SavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedCompression(s) => write!(f, "compresión no soportada: {s}"),
            Self::Decompress(s) => write!(f, "error de descompresión: {s}"),
            Self::BadFormat(s) => write!(f, "formato inválido: {s}"),
            Self::Io(s) => write!(f, "error de E/S: {s}"),
            Self::ValueOutOfRange { field, value } => {
                write!(f, "valor fuera de rango para el campo '{field}': {value}")
            }
            Self::DecompressedSizeExceeded { actual, limit } => {
                write!(
                    f,
                    "payload descomprimido excede el límite: {actual} bytes > {limit} bytes"
                )
            }
            Self::InvalidMapDimensions { width, height } => {
                write!(
                    f,
                    "dimensiones MAPS inválidas: {width}×{height}; se admiten potencias de dos entre 1 y 4096"
                )
            }
            Self::AllocationFailed { context, requested } => {
                write!(f, "no se pudo reservar {requested} bytes para {context}")
            }
        }
    }
}

impl std::error::Error for SavError {}

/// Contenido decodificado de un `.sav`.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct SavGame {
    /// Versión del savegame (`SLV_*`).
    pub version: u16,
    pub map: Map,
    /// Footers equivalentes a los del `.ottdmap` (INDP/STNN/TNBP/STXY).
    pub extras: OttdmapExtras,
    /// Estaciones del chunk `STNN` (saves con tablas, SLV ≥ 295).
    pub stations: Vec<SavStation>,
    /// Carteles importados por índice del pool SIGN.
    pub signs: Vec<crate::Sign>,
    /// Índices y etiquetas de tipo ferroviario en orden de lectura humano.
    pub rail_type_labels: Vec<(u32, [u8; 4])>,
    /// Índices y etiquetas de carretera o tranvía del bloque ROTT.
    pub road_type_labels: Vec<(u32, [u8; 4])>,
    /// Instancias del pool `Depot` del chunk `DEPT`.
    pub depots: Vec<SavDepot>,
    /// Ciudades del chunk `CITY`.
    pub towns: Vec<Town>,
    /// Referencias `CITY.psa_list` por índice de pueblo.
    pub town_persistent_storage_ids: std::collections::HashMap<u32, Vec<u32>>,
    /// Industrias del chunk `INDY` (posición/tamaño/tipo reales).
    pub industries: Vec<SavIndustry>,
    /// Pool nativo `PSAC` de registros persistentes `NewGRF`.
    pub persistent_storages: Vec<SavPersistentStorage>,
    /// Paquetes de carga físicos del chunk `CAPA`.
    pub cargo_packets: Vec<SavCargoPacket>,
    /// Pagos activos del pool `CAPY`, incluyendo liquidaciones en curso.
    pub cargo_payments: Vec<crate::CargoPaymentState>,
    /// Vehículos del chunk `VEHS` (cabezas de convoy tren/carretera).
    pub vehicles: Vec<SavVehicle>,
    /// Empresas del pool `PLYR` (dinero y color por `CompanyID`).
    pub companies: Vec<entities::SavCompany>,
    /// Dinero de la primera empresa (`PLYR`), si está presente.
    pub money: Option<i64>,
    /// Color de compañía (`Colours`) de la primera empresa (`PLYR`), si está presente.
    pub company_colour: Option<u8>,
    /// Índice `StationID` → tesela (incluye waypoints) para órdenes importadas.
    pub(crate) station_index: std::collections::HashMap<u32, entities::SavStationIndex>,
    /// Mapeo nativo de `roadstopspeclist` y `roadstoptiledata` por estación.
    /// Se conserva hasta que el stack `NewGRF` activo pueda resolver `(GRFID,
    /// localidx)` a un id de catálogo runtime.
    pub road_stop_station_data: std::collections::HashMap<u32, entities::SavRoadStopStationData>,
    /// Reloj de simulación del chunk `DATE`, si está presente.
    pub game_time: Option<date::SavGameTime>,
    /// Estado del RNG global `_random` persistido por `DATE`.
    ///
    /// Se mantiene separado del reloj para que las herramientas de paridad
    /// puedan reanudar una fase de generación sin reconstruir el stream desde
    /// la semilla de la partida.
    pub random_state: Option<[u32; 2]>,
    /// Grafo de enlaces observado (`LGRP`); vacío si el chunk falta o es legacy.
    pub link_graph: LinkGraphStats,
    /// Jobs de `CargoDist` en vuelo (`LGRJ`) y orden `LGRS` para reanudar
    /// `JoinNext` después de importar el save.
    pub(crate) linkgraph_jobs: Vec<linkgraph::SavLinkGraphJob>,
    pub(crate) linkgraph_schedule: linkgraph::SavLinkGraphSchedule,
    /// Perfil de `CargoDist` de `PATS.linkgraph.*`.
    ///
    /// Conserva los cuatro modos por clase y los segundos nativos; el core
    /// convierte sólo la cadencia al ejecutar su scheduler económico.
    pub cargo_dist: crate::flow_stat::CargoDistSettings,
    /// Landscape del save (`game_creation.landscape`); default temperate.
    pub climate: crate::Climate,
    /// Línea de nieve efectiva (`game_creation.snow_line_height`) de `PATS`.
    ///
    /// `OpenTTD` recalcula este valor al crear un mapa ártico y `GenerateTrees`
    /// lo consulta para reforzar los árboles situados por encima de la nieve.
    pub snow_line_height: u8,
    /// Lado de conducción y señales de `PATS` / `OPTS`.
    pub construction: crate::ConstructionSettings,
    /// Ajustes PBS/pathfinding persistidos en `PATS` / `OPTS`.
    pub pathfinding: crate::PathfindingSettings,
    /// Modelo de aceleración de tren persistido en `PATS` / `OPTS`.
    pub train_acceleration_model: crate::engine::TrainAccelerationModel,
    /// Multiplicador de peso de carga freight en trenes (`PATS` / `OPTS`).
    pub freight_trains: u8,
    /// Modelo de aceleración vial persistido en `PATS` / `OPTS`.
    pub road_vehicle_acceleration_model: crate::engine::RoadVehicleAccelerationModel,
    /// Límite de ruido de aeropuerto persistido en `PATS` / `OPTS`.
    pub station_noise_level: bool,
    /// Servicio de industrias con estación neutral persistido en `PATS`.
    pub serve_neutral_industries: bool,
    /// Nivel de averías persistido en `PATS` / `OPTS`.
    pub vehicle_breakdowns: u8,
    /// Sólo entregar carga a estaciones ya visitadas (`order.selectgoods`).
    pub selectgoods: bool,
    /// No mandar vehículos a servicio sin averías (`PATS` / `OPTS`).
    pub no_servicing_if_no_breakdowns: bool,
    /// Duración de subsidios en años (`PATS` / `OPTS`).
    pub subsidy_duration: u16,
    /// Multiplicador de subsidios (`PATS` / `OPTS`).
    pub subsidy_multiplier: u8,
    /// Desastres activos (`PATS` / `OPTS`).
    pub disasters_enabled: bool,
    /// Tolerancia de la autoridad municipal (`PATS` / `OPTS`).
    pub town_council_tolerance: crate::town::TownCouncilTolerance,
    /// Unidades de tiempo de economía en modo wallclock (`PATS` / `OPTS`).
    pub using_wallclock_units: bool,
    /// Cadencia de producción vanilla (`economy.type` de `PATS` / `OPTS`).
    pub economy_type: crate::economy::EconomyType,
    /// Cadencia de crecimiento urbano (`economy.town_growth_rate` de `PATS` / `OPTS`).
    pub town_growth_rate: u8,
    /// Inflación compuesta habilitada (`PATS` / `OPTS`).
    pub inflation_enabled: bool,
    /// Recesiones habilitadas (`PATS` / `OPTS`).
    pub recessions_enabled: bool,
    /// Estado económico global del chunk `ECMY`.
    pub global_economy: crate::economy::GlobalEconomy,
    /// Planificador de fundación de industrias (`IBLD`/`ITBL`).
    pub industry_builder: crate::industry_builder::IndustryBuildData,
    /// Grupos de vehículos del chunk `GRPS` (nombres/índices básicos).
    pub vehicle_groups: Vec<crate::vehicle_group::VehicleGroup>,
    /// Reglas de autoreemplazo del chunk `ERNW`.
    pub autoreplace_rules: Vec<crate::autoreplace::AutoReplaceRule>,
    /// Stack activo de configuración `NewGRF` del chunk `NGRF`.
    pub newgrf_stack: Vec<crate::newgrf_config::NewGrfEntry>,
    /// Instancias del pool `Object` del chunk `OBJS`.
    ///
    /// El chunk crudo también se conserva en [`Self::opaque_chunks`]. El
    /// escritor sólo lo reconstruye después de una mutación explícita, para
    /// que campos de versiones futuras sobrevivan a un round-trip sin cambios.
    pub objects: Vec<SavObject>,
    /// Cuerpo original de `DEPT`, separado para conservar campos futuros.
    pub(crate) dept_raw_chunk: Option<SavOpaqueChunk>,
    /// Mapeos `(GRFID, local ID) → ObjectType` del chunk `OBID`.
    pub object_mappings: Vec<SavObjectMapping>,
    /// Cuerpo original de `VEHS`, separado de `opaque_chunks` porque la tabla
    /// se reconstruye semánticamente al exportar.
    pub(crate) vehs_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `ORDL`, separado de `opaque_chunks` por el mismo
    /// motivo que `VEHS`.
    pub(crate) ordl_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `STNN`, separado de `opaque_chunks` por ser una
    /// tabla reconstruida semánticamente.
    pub(crate) stnn_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `CITY`, separado de `opaque_chunks` por ser una
    /// tabla reconstruida semánticamente.
    pub(crate) city_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `INDY`, separado de `opaque_chunks` por ser una
    /// tabla reconstruida semánticamente.
    pub(crate) indy_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `IBLD`, separado para conservar campos futuros.
    pub(crate) ibld_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `ITBL`, separado para conservar campos futuros.
    pub(crate) itbl_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `PATS`, separado para conservar ajustes desconocidos.
    pub(crate) pats_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `ECMY`, separado para conservar contadores futuros.
    pub(crate) ecmy_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `CAPY`, separado para conservar columnas futuras.
    pub(crate) capy_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `PLYR`, separado para conservar campos de compañías.
    pub(crate) plyr_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `GRPS`, separado para conservar metadatos de grupos.
    pub(crate) grps_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `ERNW`, separado para conservar reglas futuras.
    pub(crate) ernw_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `LGRP`, separado para conservar métricas futuras.
    pub(crate) lgrp_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `NGRF`, separado para conservar parámetros futuros.
    pub(crate) ngrf_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `DATE`, separado para conservar campos futuros.
    pub(crate) date_raw_chunk: Option<SavOpaqueChunk>,
    /// Cuerpo original de `CAPA`, separado para conservar campos futuros.
    pub(crate) capa_raw_chunk: Option<SavOpaqueChunk>,
    /// Chunks nativos no modelados que se conservan para round-trip.
    pub opaque_chunks: Vec<SavOpaqueChunk>,
}

/// `SLV_100`: desde esta versión `OpenTTD` persiste las reservas PBS de
/// depósitos. `AfterLoadGame()` sólo limpia el bit en saves anteriores.
const SLV_DEPOT_RESERVATION_PERSISTED: u16 = 100;
/// `vehicle.freight_trains` se introdujo en `SLV_39`.
const SLV_FREIGHT_TRAINS: u16 = 39;
/// `CompanyManagerFace::style_label` se añadió en `SLV_FACE_STYLES` (355).
const SLV_FACE_STYLES: u16 = 355;
/// `SLV_SERVE_NEUTRAL_INDUSTRIES` de `OpenTTD` (210). Antes de esta versión el
/// comportamiento histórico siempre permitía a estaciones de compañías
/// servir industrias con estación neutral.
const SLV_SERVE_NEUTRAL_INDUSTRIES: u16 = 210;

/// Estilos compilados en `table/company_face.h` del `OpenTTD` de referencia.
///
/// Los estilos `NewGRF` se resuelven en el runtime nativo. Como el importador
/// todavía conserva esas etiquetas como texto opaco, una etiqueta que no
/// pertenece a esta lista debe seguir el fallback nativo de
/// `AfterLoadGame()`: generar un estilo y sus bits consumiendo dos tiradas.
const NATIVE_FACE_STYLE_LABELS: [&str; 4] = [
    "default/face1",
    "default/face2",
    "default/face3",
    "default/face4",
];

fn afterload_face_randomization_count(version: u16, companies: &[entities::SavCompany]) -> usize {
    if version < SLV_FACE_STYLES {
        return 0;
    }
    companies
        .iter()
        .filter(|company| {
            !company
                .manager_face_style
                .as_deref()
                .is_some_and(|style| NATIVE_FACE_STYLE_LABELS.contains(&style))
        })
        .count()
}

/// Carga un savegame de `OpenTTD` desde sus bytes.
///
/// # Errors
///
/// Falla si la compresión no está soportada, el stream está corrupto o faltan
/// los chunks de mapa. Estaciones y ciudades son best-effort (vacías si su
/// decodificación falla).
#[allow(clippy::too_many_lines)]
pub fn load(raw: &[u8]) -> Result<SavGame, SavError> {
    let (data, version) = container::decompress(raw)?;
    let chunk_list = chunks::parse_chunks(&data)?;
    let ottdmap = build::export_ottdmap(&chunk_list, version)?;
    let (mut map, extras) = Map::from_ottd_binary_with_extras(&ottdmap)
        .map_err(|e| SavError::BadFormat(format!("mapa reconstruido inválido: {e:?}")))?;
    // `export_ottdmap` sólo es un transporte interno para el pipeline común;
    // el MAPH original del `.sav` es autoritativo. No apliques la heurística de
    // los viejos `.ottdmap`: cambia pendientes empinadas reales de costa.
    map.set_legacy_zero_water_height_repair(false);
    let (map_w, map_h) = map.dimensions();
    let stations = entities::stations_from_chunks(&chunk_list, map_w, version);
    let mut towns = entities::towns_from_chunks(&chunk_list, map_w, version);
    let town_persistent_storage_ids =
        entities::town_persistent_storage_ids_from_chunks(&chunk_list, version);
    rebuild_town_populations(&map, &mut towns);
    let industries = entities::industries_from_chunks(&chunk_list, map_w, version);
    let persistent_storages = entities::persistent_storages_from_chunks(&chunk_list, version);
    let cargo_packets = entities::cargo_packets_from_chunks(&chunk_list, map_w, version);
    let cargo_payments = economy::cargo_payments_from_chunks(&chunk_list);
    let order_import = orders::SavOrderImport::from_chunks(&chunk_list, version);
    let station_index = entities::station_index_from_chunks(&chunk_list, map_w, version);
    let road_stop_station_data =
        entities::road_stop_station_data_from_chunks(&chunk_list, map_w, version);
    let vehicles = entities::vehicles_from_chunks(&chunk_list, map_w, &order_import, version);
    let companies = entities::companies_from_chunks(&chunk_list, version);
    let game_time = date::game_time_from_chunks(&chunk_list, version);
    let random_state = date::random_state_from_chunks(&chunk_list);
    let money = entities::company_money_from_chunks(&chunk_list, version);
    let company_colour = entities::company_colour_from_chunks(&chunk_list, version);
    let climate = landscape::climate_from_chunks(&chunk_list).unwrap_or_default();
    let snow_line_height = landscape::snow_line_height_from_chunks(&chunk_list)
        .unwrap_or(crate::world_gen::DEF_SNOW_LINE_HEIGHT);
    let parsed_settings = settings::settings_from_chunks(&chunk_list);
    let mut global_economy = economy::global_economy_from_chunks(&chunk_list);
    global_economy.inflation_enabled = parsed_settings.inflation_enabled;
    global_economy.cargo_aging_rate = parsed_settings.cargo_aging_rate;
    global_economy.recessions_enabled = parsed_settings.recessions_enabled;
    let industry_builder = industry_builder::industry_builder_from_chunks(&chunk_list);
    let vehicle_groups = fleet::vehicle_groups_from_chunks(&chunk_list);
    let mut autoreplace_rules = fleet::autoreplace_rules_from_chunks(&chunk_list);
    fleet::assign_autoreplace_owners(&mut autoreplace_rules, &companies);
    let newgrf_stack = newgrf::newgrf_stack_from_chunks(&chunk_list);
    let objects = entities::objects_from_chunks(&chunk_list, map_w, map_h);
    let depots = entities::depots_from_chunks(&chunk_list, map_w, map_h);
    let object_mappings = entities::object_mappings_from_chunks(&chunk_list);
    let dept_raw_chunk = chunks::find_chunk(&chunk_list, "DEPT").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let vehs_raw_chunk = chunks::find_chunk(&chunk_list, "VEHS").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let ordl_raw_chunk = chunks::find_chunk(&chunk_list, "ORDL").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let stnn_raw_chunk = chunks::find_chunk(&chunk_list, "STNN").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let city_raw_chunk = chunks::find_chunk(&chunk_list, "CITY").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let indy_raw_chunk = chunks::find_chunk(&chunk_list, "INDY").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let ibld_raw_chunk = chunks::find_chunk(&chunk_list, "IBLD").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let itbl_raw_chunk = chunks::find_chunk(&chunk_list, "ITBL").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let pats_raw_chunk = chunks::find_chunk(&chunk_list, "PATS").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let ecmy_raw_chunk = chunks::find_chunk(&chunk_list, "ECMY").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let capy_raw_chunk = chunks::find_chunk(&chunk_list, "CAPY").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let plyr_raw_chunk = chunks::find_chunk(&chunk_list, "PLYR").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let grps_raw_chunk = chunks::find_chunk(&chunk_list, "GRPS").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let ernw_raw_chunk = chunks::find_chunk(&chunk_list, "ERNW").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let lgrp_raw_chunk = chunks::find_chunk(&chunk_list, "LGRP").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let ngrf_raw_chunk = chunks::find_chunk(&chunk_list, "NGRF").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let date_raw_chunk = chunks::find_chunk(&chunk_list, "DATE").map(|chunk| SavOpaqueChunk {
        name: chunk.name,
        ch_type: chunk.ch_type,
        body: chunk.body.clone(),
    });
    let cargo_pool_raw_chunk =
        chunks::find_chunk(&chunk_list, "CAPA").map(|chunk| SavOpaqueChunk {
            name: chunk.name,
            ch_type: chunk.ch_type,
            body: chunk.body.clone(),
        });
    let opaque_chunks = opaque_chunks_from_chunks(&chunk_list);
    let link_graph =
        linkgraph::link_graph_from_chunks(&chunk_list, map_w, &station_index, version, climate);
    let (linkgraph_jobs, linkgraph_schedule) =
        linkgraph::linkgraph_runtime_from_chunks(&chunk_list, map_w, map_h, climate);
    Ok(SavGame {
        version,
        map,
        extras,
        stations,
        signs: entities::signs_from_chunks(&chunk_list, map_w, map_h, version),
        rail_type_labels: entities::type_labels_from_chunks(&chunk_list, "RAIL", version),
        road_type_labels: entities::type_labels_from_chunks(&chunk_list, "ROTT", version),
        depots,
        towns,
        town_persistent_storage_ids,
        industries,
        persistent_storages,
        cargo_packets,
        cargo_payments,
        vehicles,
        companies,
        money,
        company_colour,
        station_index,
        road_stop_station_data,
        game_time,
        random_state,
        link_graph,
        linkgraph_jobs,
        linkgraph_schedule,
        cargo_dist: parsed_settings.cargo_dist,
        climate,
        snow_line_height,
        construction: parsed_settings.construction,
        pathfinding: parsed_settings.pathfinding,
        train_acceleration_model: parsed_settings.train_acceleration_model,
        freight_trains: parsed_settings.freight_trains,
        road_vehicle_acceleration_model: parsed_settings.road_vehicle_acceleration_model,
        station_noise_level: parsed_settings.station_noise_level,
        serve_neutral_industries: parsed_settings.serve_neutral_industries,
        vehicle_breakdowns: parsed_settings.vehicle_breakdowns,
        selectgoods: parsed_settings.selectgoods,
        no_servicing_if_no_breakdowns: parsed_settings.no_servicing_if_no_breakdowns,
        subsidy_duration: parsed_settings.subsidy_duration,
        subsidy_multiplier: parsed_settings.subsidy_multiplier,
        disasters_enabled: parsed_settings.disasters_enabled,
        town_council_tolerance: parsed_settings.town_council_tolerance,
        using_wallclock_units: parsed_settings.using_wallclock_units,
        economy_type: parsed_settings.economy_type,
        town_growth_rate: parsed_settings.town_growth_rate,
        inflation_enabled: parsed_settings.inflation_enabled,
        recessions_enabled: parsed_settings.recessions_enabled,
        global_economy,
        industry_builder,
        vehicle_groups,
        autoreplace_rules,
        newgrf_stack,
        objects,
        dept_raw_chunk,
        object_mappings,
        vehs_raw_chunk,
        ordl_raw_chunk,
        stnn_raw_chunk,
        city_raw_chunk,
        indy_raw_chunk,
        ibld_raw_chunk,
        itbl_raw_chunk,
        pats_raw_chunk,
        ecmy_raw_chunk,
        capy_raw_chunk,
        plyr_raw_chunk,
        grps_raw_chunk,
        ernw_raw_chunk,
        lgrp_raw_chunk,
        ngrf_raw_chunk,
        date_raw_chunk,
        capa_raw_chunk: cargo_pool_raw_chunk,
        opaque_chunks,
    })
}

/// `GetHouseNorthPart` para los IDs vanilla disponibles en el catálogo base.
///
/// `RebuildTownCaches` incrementa `num_houses` una vez por edificio, no una
/// vez por subtesela. Los IDs de una casa multitile ocupan las posiciones
/// consecutivas base, `+Y`, `+X`, `+X+Y`; por eso la regla mira los tres IDs
/// inmediatamente anteriores, como `town_cmd.cpp` del oráculo.
fn house_is_north_part(house_id: u16) -> bool {
    use crate::house_spec::{
        BUILDING_FLAG_SIZE_1X2, BUILDING_FLAG_SIZE_2X1, BUILDING_FLAG_SIZE_2X2, HouseSpec,
    };

    if house_id < 3 {
        return true;
    }
    if HouseSpec::get(house_id - 1)
        .is_some_and(|house| house.building_flags & BUILDING_FLAG_SIZE_2X1 != 0)
    {
        return false;
    }
    if HouseSpec::get(house_id - 1).is_some_and(|house| {
        house.building_flags & (BUILDING_FLAG_SIZE_1X2 | BUILDING_FLAG_SIZE_2X2) != 0
    }) {
        return false;
    }
    if HouseSpec::get(house_id - 2)
        .is_some_and(|house| house.building_flags & BUILDING_FLAG_SIZE_2X2 != 0)
    {
        return false;
    }
    if HouseSpec::get(house_id - 3)
        .is_some_and(|house| house.building_flags & BUILDING_FLAG_SIZE_2X2 != 0)
    {
        return false;
    }
    true
}

/// Reconstruye las caches `Town::population` y `Town::num_houses` como
/// `RebuildTownCaches` (`town_sl.cpp`). `OpenTTD` no persiste estos caches:
/// recorre el mapa, atribuye cada casa al `TownID` de `MAP2`, suma población
/// sólo si está terminada y cuenta un edificio una vez desde su parte norte.
///
/// La importación anterior restauraba únicamente las filas `CITY`; dejaba
/// ambas caches en cero. Eso deformaba la tasa de crecimiento, los radios de
/// zona y, con ello, el orden futuro de RNG urbano tras abrir un SAV real.
fn rebuild_town_populations(map: &Map, towns: &mut [Town]) {
    use house_population_generated::HOUSE_POPULATION;
    if towns.is_empty() {
        return;
    }
    let mut pop_by_id: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut houses_by_id: std::collections::HashMap<u32, u16> = std::collections::HashMap::new();
    let (w, h) = map.dimensions();
    for y in 0..h {
        for x in 0..w {
            #[allow(clippy::cast_possible_wrap)]
            let Some(t) = map.get(crate::map::TileCoord::new(x as i32, y as i32)) else {
                continue;
            };
            if t.kind != crate::map::TileKind::House {
                continue;
            }
            let house_id = usize::from(t.m8 & 0x0FFF);
            let town_id = u32::from(t.m2) | (u32::from(t.m2_hi) << 8);
            if t.m3 & 0x80 != 0 {
                // HouseIDs NewGRF (≥ 110) no tienen spec original: se
                // conservan como población desconocida hasta hidratar su
                // catálogo; no se inventa un valor para alterar el runtime.
                if let Some(&pop) = HOUSE_POPULATION.get(house_id) {
                    *pop_by_id.entry(town_id).or_insert(0) += u32::from(pop);
                }
            }
            let clean_house_id = u16::try_from(house_id).unwrap_or(u16::MAX);
            if house_is_north_part(clean_house_id) {
                let count = houses_by_id.entry(town_id).or_insert(0);
                *count = count.saturating_add(1);
            }
        }
    }
    for town in towns {
        town.population = pop_by_id.get(&town.id).copied().unwrap_or(0);
        town.num_houses = houses_by_id.get(&town.id).copied().unwrap_or(0);
        crate::town::update_town_radius(town);
    }
}

fn nearest_network_tile(
    map: &Map,
    from: TileCoord,
    kind: VehicleKind,
    max_dist: i32,
) -> Option<TileCoord> {
    let mut best: Option<(i32, TileCoord)> = None;
    for dy in -max_dist..=max_dist {
        for dx in -max_dist..=max_dist {
            if dx == 0 && dy == 0 {
                continue;
            }
            let c = TileCoord::new(from.x + dx, from.y + dy);
            let Some(tile_kind) = map.get_kind(c) else {
                continue;
            };
            let on_network = match kind {
                VehicleKind::Train => match map.get(c) {
                    Some(t)
                        if matches!(
                            t.kind,
                            TileKind::Rail
                                | TileKind::RailDepot
                                | TileKind::RailTunnel
                                | TileKind::RailBridge
                        ) =>
                    {
                        true
                    }
                    Some(t) if t.kind == TileKind::Station => {
                        let st = crate::station::station_type_from_m6(t.m6);
                        st == 0 || st == crate::station::STATION_TYPE_RAIL_WAYPOINT
                    }
                    _ => false,
                },
                VehicleKind::Bus | VehicleKind::Truck => matches!(
                    tile_kind,
                    TileKind::Road | TileKind::RoadTunnel | TileKind::RoadBridge
                ),
                VehicleKind::Tram => map.get(c).is_some_and(|t| {
                    matches!(
                        t.kind,
                        TileKind::Road
                            | TileKind::RoadDepot
                            | TileKind::RoadTunnel
                            | TileKind::RoadBridge
                    ) && crate::road_type::tram_track_bits(&t) != 0
                }),
                VehicleKind::Ship => matches!(tile_kind, TileKind::Water | TileKind::ShipDepot),
                VehicleKind::Aircraft => true,
            };
            if !on_network {
                continue;
            }
            let d = dx.abs() + dy.abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c));
            }
        }
    }
    best.map(|(_, c)| c)
}

/// `true` si el vehículo ya está sobre una tesela válida de su red (no hay que
/// teletransportarlo aunque YAPF falle por path signal / PBS).
fn vehicle_already_on_own_network(map: &Map, vehicle: &Vehicle) -> bool {
    let Some(tile) = map.get(vehicle.pos) else {
        return false;
    };
    match vehicle.kind {
        VehicleKind::Train => {
            matches!(
                tile.kind,
                TileKind::Rail
                    | TileKind::RailDepot
                    | TileKind::RailTunnel
                    | TileKind::RailBridge
                    | TileKind::Station
            ) && (tile.kind != TileKind::Station || {
                let st = crate::station::station_type_from_m6(tile.m6);
                st == 0 || st == crate::station::STATION_TYPE_RAIL_WAYPOINT
            })
        }
        VehicleKind::Bus | VehicleKind::Truck => matches!(
            tile.kind,
            TileKind::Road
                | TileKind::RoadDepot
                | TileKind::RoadTunnel
                | TileKind::RoadBridge
                | TileKind::Station
        ),
        VehicleKind::Tram => {
            matches!(
                tile.kind,
                TileKind::Road | TileKind::RoadDepot | TileKind::RoadTunnel | TileKind::RoadBridge
            ) && crate::road_type::tram_track_bits(&tile) != 0
        }
        VehicleKind::Ship => matches!(tile.kind, TileKind::Water | TileKind::ShipDepot),
        VehicleKind::Aircraft => true,
    }
}

/// Si un vehículo importado no tiene ruta (p. ej. en depósito sin boca a la red),
/// lo coloca en la tesela de red más cercana con ruta al destino de la orden.
///
/// No mueve vehículos que ya están sobre su red: un path signal oneway puede
/// hacer fallar `find_path` sin que la posición del `.sav` sea inválida.
fn reconcile_imported_vehicle_position(
    map: &Map,
    stations: &[crate::station::Station],
    vehicle: &mut Vehicle,
) {
    if vehicle.orders.is_empty() {
        return;
    }
    vehicle.sync_order_destination_with_stations(map, stations);
    let net = pathfinder::path_network_for_vehicle(vehicle.kind);
    if pathfinder::find_path(map, vehicle.pos, vehicle.dest, net).is_some() {
        return;
    }
    if vehicle_already_on_own_network(map, vehicle) {
        return;
    }
    let Some(net_tile) = nearest_network_tile(map, vehicle.pos, vehicle.kind, 12) else {
        return;
    };
    if pathfinder::find_path(map, net_tile, vehicle.dest, net).is_some() {
        vehicle.pos = net_tile;
        vehicle.origin = net_tile;
    }
}

/// `true` si el footprint guardado (`w`×`h`, ya rotado) está transpuesto
/// respecto al spec base → hay que iterar `airport_spec_tiles` con eje Y.
fn airport_axis_y_from_saved_footprint(spec: AirportSpecId, w: u16, h: u16) -> bool {
    let Some(def) = airport_spec_def(spec) else {
        return false;
    };
    let (w, h) = (i32::from(w), i32::from(h));
    def.size_x != def.size_y && w == def.size_y && h == def.size_x
}

/// Fase de vuelo MVP aproximada desde el heading FTA importado del save.
///
/// Best-effort: `OpenTTD` no persiste una fase equivalente; se infiere del
/// heading (`AirportMovementStates`) para que el FSM MVP arranque coherente.
fn aircraft_phase_from_airport_heading(h: AirportHeading) -> AircraftPhase {
    match h {
        AirportHeading::Hangar => AircraftPhase::InHangar,
        AirportHeading::Takeoff
        | AirportHeading::StartTakeoff
        | AirportHeading::EndTakeoff
        | AirportHeading::HeliTakeoff => AircraftPhase::Takeoff,
        AirportHeading::Landing
        | AirportHeading::EndLanding
        | AirportHeading::HeliLanding
        | AirportHeading::HeliEndLanding => AircraftPhase::Landing,
        AirportHeading::Flying => AircraftPhase::Flying,
        _ => AircraftPhase::Taxi,
    }
}

fn stop_kind_from_facilities(facilities: u8) -> StopKind {
    if facilities & FACIL_TRAIN != 0 {
        StopKind::RailStation
    } else if facilities & FACIL_BUS_STOP != 0 {
        StopKind::BusStop
    } else if facilities & FACIL_AIRPORT != 0 {
        StopKind::Airport
    } else if facilities & FACIL_DOCK != 0 {
        StopKind::Dock
    } else {
        // Camión por defecto.
        let _ = FACIL_TRUCK_STOP;
        StopKind::TruckStop
    }
}

/// Píxeles consumidos en la tesela hacia el cruce, desde `x_pos`/`y_pos`/`direction`.
///
/// Deltas de tesela `OpenTTD` (`_tileoffs_by_dir` en `map.cpp`):
/// `NE=(-1,0)`, `SE=(0,+1)`, `SW=(+1,0)`, `NW=(0,-1)`. El eje que avanza
/// determina la fracción; sentido negativo → `15 - fract`.
fn rail_pixel_from_openttd_pos(x_pos: i32, y_pos: i32, direction: u8) -> u8 {
    use crate::vehicle::{DIR_E, DIR_N, DIR_NW, DIR_S, DIR_SE, DIR_SW, DIR_W};
    let xf = u8::try_from(x_pos.rem_euclid(16)).unwrap_or(0);
    let yf = u8::try_from(y_pos.rem_euclid(16)).unwrap_or(0);
    match direction {
        DIR_SW => xf,
        DIR_SE => yf,
        DIR_NW => 15u8.saturating_sub(yf),
        DIR_N => 15u8.saturating_sub(xf).min(15u8.saturating_sub(yf)),
        DIR_S => xf.min(yf),
        DIR_E => 15u8.saturating_sub(xf).min(yf),
        DIR_W => xf.min(15u8.saturating_sub(yf)),
        // `DIR_NE` y fallback: eje X decreciente.
        _ => 15u8.saturating_sub(xf),
    }
}

/// IDs vanilla de motor rail de `OpenTTD` no son contiguos con el catálogo Rust:
/// entre Kirby (0) y Chaney (8) están locomotoras de otros climas.
fn vanilla_train_engine_id(openttd_id: u16) -> Option<u16> {
    let id = match openttd_id {
        0 => 100,  // Kirby Paul Tank
        8 => 101,  // Chaney 'Jubilee'
        9 => 102,  // Ginzu 'A4'
        10 => 103, // SH '8P'
        11 => 104, // Manley-Morel
        12 => 105, // Dash
        13 => 106, // SH/Hendry '25'
        14 => 107, // UU '37'
        15 => 108, // Floss '47'
        22 => 109, // SH '125'
        23 => 110, // SH '30'
        24 => 111, // SH '40'
        25 => 112, // T.I.M.
        26 => 113, // AsiaStar
        _ => return None,
    };
    Some(id)
}

/// IDs vanilla de road vehicles que el catálogo del port puede ejecutar.
///
/// Los camiones por carga comparten chasis y dinámica en `OpenTTD`; se pliegan
/// sobre el representative que tenemos en catálogo, manteniendo el `cargo_type`
/// real del `VEHS` para la carga y la física.
fn vanilla_road_engine_id(openttd_id: u16, kind: VehicleKind) -> Option<u16> {
    let id = match kind {
        VehicleKind::Bus => match openttd_id {
            116 => crate::engine::ENGINE_BUS_MPS,
            117 => crate::engine::ENGINE_BUS_HEREFORD,
            118 => crate::engine::ENGINE_BUS_FOSTER,
            _ => return None,
        },
        VehicleKind::Truck => match openttd_id {
            126 => crate::engine::ENGINE_TRUCK_MPS,
            // Balogh: coal, goods, steel, armoured, paper, water, fruit y rubber.
            123 | 138 | 150 | 153 | 160 | 166 | 168 | 171 => {
                crate::engine::ENGINE_TRUCK_BALOGH_GOODS
            }
            139 => crate::engine::ENGINE_TRUCK_CRAIGHEAD_GOODS,
            // Goss: goods, grain y copper.
            140 | 143 | 164 => crate::engine::ENGINE_TRUCK_GOSS_GOODS,
            _ => return None,
        },
        _ => return None,
    };
    Some(id)
}

/// Convierte las referencias `STNN.goods` + `CAPA` a la cola de packets core.
///
/// La reserva conserva el total legacy y, cuando el slot es conocido, también
/// se hidrata por `CargoType`. Los packets mantienen cargo, origen, edad y
/// próximo hop individualmente.
fn hydrate_sav_station_cargo(
    station: &mut Station,
    saved_cargo: &[entities::SavStationCargo],
    packets_by_id: &HashMap<u32, &entities::SavCargoPacket>,
    station_positions: &HashMap<u32, TileCoord>,
    climate: crate::Climate,
    save_version: u16,
) {
    let mut imported = Vec::new();
    let mut reserved = 0_u32;
    let mut reserved_by_cargo = BTreeMap::<crate::CargoType, u32>::new();
    for entry in saved_cargo {
        reserved = reserved.saturating_add(entry.reserved);
        let Some(cargo) = import::cargo_from_sav_slot(entry.cargo_slot, climate, &[], save_version)
        else {
            continue;
        };
        if entry.reserved > 0 {
            let known = reserved_by_cargo.entry(cargo).or_default();
            *known = known.saturating_add(entry.reserved);
        }
        for packet_id in &entry.packet_ids {
            let Some(saved) = packets_by_id.get(packet_id) else {
                continue;
            };
            let mut packet =
                crate::CargoPacket::new(cargo, saved.count, saved.source_xy.unwrap_or(station.pos));
            packet.source_xy = saved.source_xy;
            packet.periods_in_transit = saved.periods_in_transit;
            packet.feeder_share = saved.feeder_share;
            packet.first_station = saved
                .source_station_id
                .and_then(|id| station_positions.get(&id).copied());
            packet.next_hop = saved
                .next_hop_station_id
                .and_then(|id| station_positions.get(&id).copied());
            imported.push(packet);
        }
    }
    station.push_waiting_packets(imported);
    // `reserved_count` puede superar el stock que queda en STNN cuando una
    // parte ya fue transferida a un vehículo como `MTA_LOAD`. La reconciliación
    // posterior a la hidratación de VEHS conserva ese caso y limita sólo los
    // saves que no tienen ningún vehículo que respalde la reserva.
    station.cargo_packets.reserved = reserved;
    station.cargo_packets.reserved_by_cargo = reserved_by_cargo;
}

/// Reasocia las reservas `MTA_LOAD` importadas con su estación de origen.
///
/// En el wire nativo la estación ya no contiene los packets reservados: éstos
/// viven en `CAPA` referenciados por `VEHS`, mientras `STNN.goods[].reserved`
/// conserva el contador. El port guarda la estación en el runtime para poder
/// ejecutar el retorno; aquí se reconstruye también la parte física del
/// contador y se recortan únicamente reservas sin respaldo.
fn reconcile_sav_vehicle_cargo_reservations(state: &mut GameState) {
    let mut pending: HashMap<(TileCoord, crate::CargoType), u32> = HashMap::new();
    for vehicle in &state.vehicles {
        let Some(station) = vehicle.cargo_packets.reservation_station else {
            continue;
        };
        let Some(cargo) = vehicle.cargo_packets.reservation_cargo else {
            continue;
        };
        let amount = vehicle.cargo_packets.reserved_count();
        if amount > 0 {
            let entry = pending.entry((station, cargo)).or_default();
            *entry = entry.saturating_add(amount);
        }
    }

    for station in &mut state.stations {
        let station_pos = station.pos;
        let pending_for_station: Vec<_> = pending
            .iter()
            .filter(|((pos, _), _)| *pos == station_pos)
            .map(|((_, cargo), amount)| (*cargo, *amount))
            .collect();
        let pending_total = pending_for_station
            .iter()
            .map(|(_, amount)| *amount)
            .fold(0, u32::saturating_add);
        let max_reserved = station
            .cargo_packets
            .total_count()
            .saturating_add(pending_total);
        let capped_reserved = station.cargo_packets.reserved.min(max_reserved);
        let mut remaining_known = capped_reserved;
        let cargo_keys: Vec<_> = station
            .cargo_packets
            .reserved_by_cargo
            .keys()
            .copied()
            .collect();
        for cargo in cargo_keys {
            let amount = station
                .cargo_packets
                .reserved_by_cargo
                .get(&cargo)
                .copied()
                .unwrap_or(0)
                .min(remaining_known);
            if amount == 0 {
                station.cargo_packets.reserved_by_cargo.remove(&cargo);
            } else if let Some(entry) = station.cargo_packets.reserved_by_cargo.get_mut(&cargo) {
                *entry = amount;
                remaining_known = remaining_known.saturating_sub(amount);
            }
        }
        station.cargo_packets.reserved = capped_reserved;
        station.cargo_packets.reserved_physically_by_cargo.clear();
        for (cargo, amount) in pending_for_station {
            let physical = amount.min(
                station
                    .cargo_packets
                    .reserved_by_cargo
                    .get(&cargo)
                    .copied()
                    .unwrap_or(0),
            );
            if physical > 0 {
                station
                    .cargo_packets
                    .reserved_physically_by_cargo
                    .insert(cargo, physical);
            }
        }
    }
}

fn hydrate_sav_packet_list(
    packets: &mut crate::cargo_packet::VehicleCargoList,
    packet_ids: &[u32],
    cargo: Option<crate::CargoType>,
    vehicle_pos: TileCoord,
    packets_by_id: &HashMap<u32, &entities::SavCargoPacket>,
    station_positions: &HashMap<u32, TileCoord>,
) {
    let Some(cargo) = cargo else {
        return;
    };
    for packet_id in packet_ids {
        let Some(saved_packet) = packets_by_id.get(packet_id) else {
            continue;
        };
        let mut packet = crate::CargoPacket::new(
            cargo,
            saved_packet.count,
            saved_packet.source_xy.unwrap_or(vehicle_pos),
        );
        packet.source_xy = saved_packet.source_xy;
        packet.periods_in_transit = saved_packet.periods_in_transit;
        packet.feeder_share = saved_packet.feeder_share;
        packet.travelled.x = saved_packet.travelled_x;
        packet.travelled.y = saved_packet.travelled_y;
        packet.first_station = saved_packet
            .source_station_id
            .and_then(|id| station_positions.get(&id).copied());
        packet.next_hop = saved_packet
            .next_hop_station_id
            .and_then(|id| station_positions.get(&id).copied());
        packets.push(packet);
    }
}

fn hydrate_sav_vehicle_cargo(
    vehicle: &mut Vehicle,
    saved: &entities::SavVehicle,
    packets_by_id: &HashMap<u32, &entities::SavCargoPacket>,
    station_positions: &HashMap<u32, TileCoord>,
    climate: crate::Climate,
    save_version: u16,
) {
    let cargo = import::cargo_from_sav_slot(saved.cargo_type, climate, &[], save_version);
    vehicle.cargo_packets.action_counts = saved.cargo_action_counts;
    hydrate_sav_packet_list(
        &mut vehicle.cargo_packets,
        &saved.cargo_packet_ids,
        cargo,
        vehicle.pos,
        packets_by_id,
        station_positions,
    );
    if vehicle.cargo_packets.is_empty() {
        vehicle.cargo = u32::from(saved.cargo);
        vehicle.cargo_type = cargo;
        vehicle.cargo_transit_ticks = 0;
        vehicle.ensure_packets_from_legacy();
    } else {
        vehicle.sync_cargo_from_packets();
    }
    // `ensure_packets_from_legacy` reemplaza la lista vacía por un packet
    // sintético; restaurar después los contadores nativos evita perderlos en
    // saves sin referencias `CAPA`.
    vehicle.cargo_packets.action_counts = saved.cargo_action_counts;
    if vehicle.cargo_packets.reserved_count() > 0
        && let Some(station_id) = saved.last_station_visited.or(saved.last_loading_station)
        && let Some(station) = station_positions.get(&station_id)
        && let Some(cargo) = cargo
    {
        vehicle.cargo_packets.reservation_station = Some(*station);
        vehicle.cargo_packets.reservation_cargo = Some(cargo);
    }
}

/// Conserva el mapeo nativo por tesela de road stops hasta que el catálogo
/// `NewGRF` se reconstruya después de cargar el save. `m8[0..6]` es el índice de
/// `roadstopspeclist`; la identidad `(GRFID, localidx)` queda en el estado de
/// la tesela y `apply_newgrf_roadstops` la reata al id local del catálogo.
fn hydrate_sav_road_stop_tiles(
    state: &mut GameState,
    saved: &HashMap<u32, entities::SavRoadStopStationData>,
) {
    for station_index in 0..state.stations.len() {
        let Some(station_id) = state.stations[station_index].ottd_station_id else {
            continue;
        };
        let Some(data) = saved.get(&station_id) else {
            continue;
        };
        for tile_data in &data.tiles {
            let Some(tile) = state.map.get(tile_data.tile) else {
                continue;
            };
            let tile_station_id = u32::from(tile.m2) | (u32::from(tile.m2_hi) << 8);
            if tile_station_id != station_id || tile.kind != TileKind::Station {
                continue;
            }
            let spec_index = usize::from(tile.m8 & 0x3F);
            if spec_index == 0 {
                continue;
            }
            let Some(binding) = data.specs.get(spec_index) else {
                continue;
            };
            let tile_state =
                state.stations[station_index].ensure_road_stop_tile_state(tile_data.tile);
            tile_state.spec = None;
            tile_state.saved_grfid = Some(binding.grfid);
            tile_state.saved_local_id = Some(binding.localidx);
            tile_state.random_bits = tile_data.random_bits;
            tile_state.animation_frame = tile_data.animation_frame;
        }
        state.stations[station_index].sync_legacy_road_stop_anchor();
    }
}

fn quarterly_entry_from_sav(
    entry: &entities::SavCompanyEconomy,
) -> crate::economy_quarterly::QuarterlyEconomyEntry {
    crate::economy_quarterly::QuarterlyEconomyEntry {
        income: u64::try_from(entry.income).unwrap_or(0),
        expenses: quarterly_expense_from_sav(entry.expenses),
        deliveries: crate::economy_quarterly::delivered_cargo_total(&entry.delivered_cargo),
        delivered_cargo: entry.delivered_cargo.clone(),
        performance_history: entry.performance_history,
        company_value: entry.company_value,
    }
}

/// El core acumula costes como magnitudes positivas, pero `OpenTTD` los guarda
/// en `CompanyEconomyEntry::expenses` como `Money` negativo.
fn quarterly_expense_from_sav(value: i64) -> u64 {
    if value.is_negative() {
        value.unsigned_abs()
    } else {
        u64::try_from(value).unwrap_or(0)
    }
}

/// Hidrata `PLYR.cur_economy` y `PLYR.old_economy` en el historial que usa el
/// runtime. `OpenTTD` guarda el histórico más reciente primero; el core lo
/// mantiene cronológico para que los gráficos puedan iterarlo naturalmente.
fn hydrate_company_economy_history(
    company: &mut crate::company::Company,
    cur_economy: Option<&entities::SavCompanyEconomy>,
    old_economy: &[entities::SavCompanyEconomy],
    economy_month: u8,
) {
    let history = &mut company.quarterly_economy;
    if let Some(current) = cur_economy {
        history.cur_income = u64::try_from(current.income).unwrap_or(0);
        history.cur_expenses = quarterly_expense_from_sav(current.expenses);
        history.cur_deliveries =
            crate::economy_quarterly::delivered_cargo_total(&current.delivered_cargo);
        history
            .cur_delivered_cargo
            .clone_from(&current.delivered_cargo);
        history.cur_company_value = current.company_value;
        history.cur_performance_history = current.performance_history;
        // Los cierres de OpenTTD ocurren en los meses 0/3/6/9. Restaurar la
        // fase evita sumar tres meses nuevos antes del siguiente cierre.
        history.months_in_quarter = economy_month % 3;
    }
    if !old_economy.is_empty() {
        history.samples = old_economy
            .iter()
            .take(crate::economy_quarterly::ECONOMY_HISTORY_QUARTERS)
            .rev()
            .map(quarterly_entry_from_sav)
            .collect();
    }
}

impl GameState {
    /// Estado jugable desde un save de `OpenTTD`: mapa, estaciones, ciudades,
    /// vehículos (cabezas de convoy) y dinero de la empresa.
    ///
    /// Industrias, stock de producción y paquetes de carga se hidratan en el
    /// core desde `INDY`/`STNN`/`CAPA`, para que cliente, herramientas y
    /// servidores partan del mismo estado importado.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn from_sav_game(mut sav: SavGame) -> Self {
        let clear_legacy_depot_reservations = sav.version < SLV_DEPOT_RESERVATION_PERSISTED;
        // `ANIT` sigue opaco para industrias/estaciones/objetos hasta que
        // compartan un dispatcher común, pero la sublista de casas conserva
        // su orden antes del primer tick: ascensores vanilla y entradas
        // NewGRF comparten el stream global.
        let animated_tile_indices =
            animated_tile_indices_from_opaque_chunks(&sav.opaque_chunks).unwrap_or_default();
        let linkgraph_jobs = std::mem::take(&mut sav.linkgraph_jobs);
        let linkgraph_schedule = std::mem::take(&mut sav.linkgraph_schedule);
        let dept_raw_chunk = sav.dept_raw_chunk.take();
        // Antes de SLV 354, ORDL.first apunta a ORDR. El exportador escribe
        // órdenes inline y renumera las listas y sus referencias VEHS juntas.
        // Reutilizar cualquiera de las dos tablas legacy pierde las órdenes
        // o las asigna a otro vehículo aun si la semántica no cambió.
        let inline_orders = sav.version >= orders::SLV_ORDERS_OWNED_BY_ORDERLIST;
        let vehs_raw_chunk = sav.vehs_raw_chunk.take().filter(|_| inline_orders);
        let ordl_raw_chunk = sav.ordl_raw_chunk.take().filter(|_| inline_orders);
        let stnn_raw_chunk = sav.stnn_raw_chunk.take();
        let city_raw_chunk = sav.city_raw_chunk.take();
        let indy_raw_chunk = sav.indy_raw_chunk.take();
        let ibld_raw_chunk = sav.ibld_raw_chunk.take();
        let itbl_raw_chunk = sav.itbl_raw_chunk.take();
        let pats_raw_chunk = sav.pats_raw_chunk.take();
        let ecmy_raw_chunk = sav.ecmy_raw_chunk.take();
        let capy_raw_chunk = sav.capy_raw_chunk.take();
        let plyr_raw_chunk = sav.plyr_raw_chunk.take();
        let grps_raw_chunk = sav.grps_raw_chunk.take();
        let ernw_raw_chunk = sav.ernw_raw_chunk.take();
        let lgrp_raw_chunk = sav.lgrp_raw_chunk.take();
        let ngrf_raw_chunk = sav.ngrf_raw_chunk.take();
        let date_raw_chunk = sav.date_raw_chunk.take();
        let cargo_pool_raw_chunk = sav.capa_raw_chunk.take();
        let random_state = sav.random_state;
        let afterload_face_randomizations =
            afterload_face_randomization_count(sav.version, &sav.companies);
        let mut map = sav.map;
        normalize_rail_trackbits_from_neighbors(&mut map);
        // `AfterLoadGame()` de OpenTTD sólo reconstruye estas reservas para
        // saves anteriores a `SLV_100`; en una partida moderna el bit es parte
        // del estado visible (overlay PBS del depósito).
        if clear_legacy_depot_reservations {
            crate::depot::clear_all_depot_reservations(&mut map);
        }
        let mut state = Self::from_map(map);
        // La codificación de cargo cambió de slots por clima a IDs globales
        // en `SLV_55`; conservar la versión permite hidratar correctamente
        // las filas nativas durante este load y cualquier rehidratación de
        // catálogos posterior.
        state.sav_version = Some(sav.version);
        state.signs = sav.signs;
        state.next_sign_id = state
            .signs
            .iter()
            .map(|sign| sign.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        if let Some(random_state) = random_state {
            state.random = crate::linkgraph_parity::Randomizer {
                state: random_state,
            };
            // `AfterLoadGame()` llama `RandomiseCompanyManagerFace()` cuando
            // no puede resolver `face_style`; ese fallback consume primero la
            // selección del estilo y luego los bits del rostro.
            for _ in 0..afterload_face_randomizations {
                let _ = state.random.next();
                let _ = state.random.next();
            }
        }
        state.climate = sav.climate;
        state.snow_line_height = sav.snow_line_height;
        state.global_economy = sav.global_economy;
        state.global_economy.inflation_enabled = sav.inflation_enabled;
        state.global_economy.recessions_enabled = sav.recessions_enabled;
        state.industry_builder = sav.industry_builder;
        state.industry_builder.ensure_type_count();
        state.sync_scaled_max_loan();
        state.cargo_payments = sav.cargo_payments;
        state.construction = sav.construction;
        state.pathfinding = sav.pathfinding;
        state.train_acceleration_model = sav.train_acceleration_model;
        state.freight_trains = if sav.version < SLV_FREIGHT_TRAINS {
            1
        } else {
            sav.freight_trains.max(1)
        };
        state.road_vehicle_acceleration_model = sav.road_vehicle_acceleration_model;
        state.station_noise_level = sav.station_noise_level;
        state.serve_neutral_industries = if sav.version < SLV_SERVE_NEUTRAL_INDUSTRIES {
            true
        } else {
            sav.serve_neutral_industries
        };
        state.vehicle_breakdowns = sav.vehicle_breakdowns;
        state.cargo_dist = sav.cargo_dist;
        state.order.selectgoods = sav.selectgoods;
        state.no_servicing_if_no_breakdowns = sav.no_servicing_if_no_breakdowns;
        state.subsidy_duration = sav.subsidy_duration;
        state.subsidy_multiplier = sav.subsidy_multiplier;
        state.disasters_enabled = sav.disasters_enabled;
        state.town_council_tolerance = sav.town_council_tolerance;
        state.using_wallclock_units = sav.using_wallclock_units;
        state.economy_type = sav.economy_type;
        state.town_growth_rate = sav.town_growth_rate;
        state.vehicle_groups = sav.vehicle_groups;
        state.autoreplace_rules = sav.autoreplace_rules;
        state.newgrf_stack = if sav.newgrf_stack.is_empty() {
            crate::newgrf_config::default_vanilla_stack()
        } else {
            sav.newgrf_stack
        };
        state.objects = sav.objects;
        state.depots = sav.depots;
        state.object_mappings = sav.object_mappings;
        state
            .sav_persistent_storages
            .clone_from(&sav.persistent_storages);
        state.sav_industry_histories.clone_from(&sav.industries);
        state.sav_objects_dirty = false;
        state.sav_object_mappings_dirty = false;
        state.sav_opaque_chunks = sav.opaque_chunks;
        for tile_index in animated_tile_indices {
            let Some(coord) = crate::map::tile_index_to_coord(tile_index, &state.map) else {
                continue;
            };
            if state
                .map
                .get(coord)
                .is_some_and(crate::map::house_tile_has_modeled_animation)
            {
                crate::map::add_house_animation_to_queue(&mut state.active_house_animations, coord);
            }
        }
        if let Some(time) = sav.game_time {
            // `DATE` persiste un contador de simulación y dos relojes
            // independientes. Derivar alguno de los tres a partir de otro
            // desplaza partidas reales (y pierde `date_fract`), por eso se
            // hidratan por separado igual que `AfterLoadGame` de OpenTTD.
            state.tick = crate::GameTick::new(time.tick);
            // `DATE.cur_tileloop_tile` es el estado del LFSR, no una función
            // del tick. `AfterLoadGame` normaliza cero a uno porque el LFSR
            // no puede quedar bloqueado; conservar esa regla evita cambiar la
            // primera franja de `RunTileLoop` después de abrir un SAV nativo.
            state.cur_tileloop_tile = if time.cur_tileloop_tile == 0 {
                crate::map::tile_loop::default_cur_tileloop_tile()
            } else {
                time.cur_tileloop_tile
            };
            state.trees_tick_counter = time.trees_tick_counter;
            state.calendar = crate::timer::CalendarTimer::from_openttd_date(
                time.calendar_date,
                time.calendar_date_fract,
                time.calendar_sub_date_fract,
            );
            state.economy_timer = crate::timer::EconomyTimer::from_openttd_date(
                time.economy_date,
                time.economy_date_fract,
                time.days_since_last_month,
                state.using_wallclock_units,
            );
        } else {
            // Sólo los saves antiguos sin `DATE` necesitan la migración desde
            // tick. El modo wallclock se fija antes para que no derive el
            // reloj económico como calendario.
            state.sync_timers_from_tick();
        }
        state.jgr_tunnels_from_footer = sav.extras.jgr_tunnels_from_tnbp();
        state.towns = sav.towns;
        state.sav_town_persistent_storage_ids = sav.town_persistent_storage_ids;
        let town_persistent_storage_ids = state.sav_town_persistent_storage_ids.clone();
        let persistent_storages = state.sav_persistent_storages.clone();
        import::hydrate_sav_town_persistent_storage(
            &mut state,
            &town_persistent_storage_ids,
            &persistent_storages,
        );
        for town in &mut state.towns {
            town.hydrate_native_growth_stats();
            // `CITY.goal` ya se importa desde el save. Sólo inicializar las
            // metas cuando la tabla no las traía (por ejemplo, saves antiguos)
            // evita borrar metas nativas o de GameScript al hidratar el estado.
            if town.goals == [0; crate::town::TOWN_GROWTH_EFFECT_COUNT] {
                town.init_growth_goals(state.climate);
            }
        }
        // `AfterLoadGame` reconstruye las caches que `CITY` no persiste.
        // Debe suceder antes de cualquier timer mensual: la tasa y el
        // contador de crecimiento dependen de `num_houses`, y los radios
        // reconstruidos también participan en los gates de estación.
        rebuild_town_populations(&state.map, &mut state.towns);
        if let Some(money) = sav.money {
            state.economy.money = money;
        }
        if let Some(colour) = sav.company_colour {
            state.company_colour = colour;
        }
        let has_company_rows = !sav.companies.is_empty();
        let economy_month = state.economy_timer.month;
        for company in sav.companies {
            let Ok(id) = u8::try_from(company.id) else {
                continue;
            };
            let index = usize::from(id);
            while state.companies.len() <= index {
                let next_id = u8::try_from(state.companies.len()).unwrap_or(u8::MAX);
                let mut created = crate::company::Company::player(
                    crate::game_state::CompanyEconomy::default(),
                    crate::company::first_free_company_colour(&state.companies),
                );
                created.id = crate::CompanyId(next_id);
                created.name = format!("Compañía {}", u16::from(next_id) + 1);
                state.companies.push(created);
            }
            if let Some(target) = state.companies.get_mut(index) {
                target.economy.money = company.money;
                if let Some(loan) = company.loan {
                    target.economy.loan = loan;
                }
                if let Some(max_loan) = company.max_loan {
                    target
                        .economy
                        .set_sav_max_loan(max_loan, state.global_economy.scaled_max_loan());
                }
                target.set_colour(company.colour);
                if company.liveries.is_empty() {
                    // OpenTTD llama `ResetCompanyLivery` para saves anteriores
                    // al campo: ambos canales vuelven al color de compañía.
                    target.reset_liveries();
                } else {
                    target.set_liveries(company.liveries);
                }
                if let Some(name) = company.name {
                    target.name = name;
                }
                if let Some(name) = company.president_name {
                    target.president_name = Some(name);
                }
                target.allow_list = company.allow_list;
                if let Some(face) = company.manager_face {
                    target.manager_face = face;
                }
                if let Some(style) = company.manager_face_style {
                    target.manager_face_style = Some(style);
                }
                if let Some(value) = company.money_fraction {
                    target.money_fraction = value;
                }
                if let Some(value) = company.block_preview {
                    target.block_preview = value;
                }
                if let Some(value) = company.hq_tile {
                    target.hq_tile = value;
                }
                if let Some(value) = company.last_build_tile {
                    target.last_build_tile = value;
                }
                if let Some(value) = company.inaugurated_year {
                    target.inaugurated_year = value;
                }
                if let Some(value) = company.inaugurated_year_calendar {
                    target.inaugurated_year_calendar = value;
                }
                if let Some(is_ai) = company.is_ai {
                    target.is_ai = is_ai;
                }
                if let Some(months) = company.bankruptcy_months {
                    target.bankruptcy_months = months;
                }
                if let Some(value) = company.bankruptcy_asked {
                    target.bankruptcy_asked = value;
                }
                if let Some(value) = company.bankruptcy_timeout {
                    target.bankruptcy_timeout = value;
                }
                if let Some(value) = company.bankruptcy_value {
                    target.bankruptcy_value = value;
                }
                if let Some(values) = company.yearly_expenses {
                    target.yearly_expenses = normalize_company_yearly_expenses(&values);
                }
                if let Some(value) = company.terraform_limit {
                    target.terraform_limit = value;
                }
                if let Some(value) = company.clear_limit {
                    target.clear_limit = value;
                }
                if let Some(value) = company.tree_limit {
                    target.tree_limit = value;
                }
                hydrate_company_economy_history(
                    target,
                    company.cur_economy.as_ref(),
                    &company.old_economy,
                    economy_month,
                );
                if let Some(value) = company.engine_renew {
                    target.engine_renew = value;
                }
                if let Some(value) = company.engine_renew_months {
                    target.engine_renew_months = value;
                }
                if let Some(value) = company.engine_renew_money {
                    target.engine_renew_money = i64::from(value);
                }
                target.engine_renew_list_head = company.engine_renew_list_head;
                if let Some(value) = company.renew_keep_length {
                    target.renew_keep_length = value;
                }
                if let Some(value) = company.servint_ispercent {
                    target.servint_ispercent = value;
                }
                if let Some(value) = company.servint_trains {
                    target.servint_trains = value;
                }
                if let Some(value) = company.servint_roadveh {
                    target.servint_roadveh = value;
                }
                if let Some(value) = company.servint_aircraft {
                    target.servint_aircraft = value;
                }
                if let Some(value) = company.servint_ships {
                    target.servint_ships = value;
                }
            }
        }
        if has_company_rows {
            state.sync_mirrors_from_active();
        } else {
            // Los saves sintéticos/legacy sólo traen los espejos PLYR
            // `money`/`colour`; absorberlos en la compañía evita que el pool
            // por defecto (100 000) los pise.
            state.sync_active_from_mirrors();
        }
        // `ENGN.company_avail` y la oferta activa no forman parte de `PLYR`.
        // Rehidratarlo después del pool de compañías mantiene las excepciones
        // de preview disponibles para la UI y para el siguiente tick.
        rehydrate_sav_engine_pool(&mut state);
        let engine_mappings = engine::mappings_from_opaque(&state.sav_opaque_chunks);
        let station_positions: HashMap<u32, TileCoord> = sav
            .station_index
            .iter()
            .map(|(&station_id, index)| (station_id, index.pos))
            .collect();
        let cargo_packets_by_id: HashMap<u32, &entities::SavCargoPacket> = sav
            .cargo_packets
            .iter()
            .map(|packet| (packet.packet_id, packet))
            .collect();
        // Indexar una sola vez las piezas de aeropuerto importadas. `m2` es
        // el `StationID` y `m6` identifica el tipo de estación del tile.
        let mut imported_airport_tiles: HashMap<u32, Vec<TileCoord>> = HashMap::new();
        // `STNN` conserva una sola fila lógica, mientras cada muelle ocupa
        // dos piezas `MP_STATION`. Indexarlas por `MAP2` permite reconstruir
        // la huella completa al importar un save.
        let mut imported_dock_tiles: HashMap<u32, Vec<TileCoord>> = HashMap::new();
        let mut imported_road_stop_tiles: HashMap<u32, Vec<TileCoord>> = HashMap::new();
        let (map_w, map_h) = state.map.dimensions();
        for y in 0..map_h {
            let Ok(y) = i32::try_from(y) else {
                continue;
            };
            for x in 0..map_w {
                let Ok(x) = i32::try_from(x) else {
                    continue;
                };
                let c = TileCoord::new(x, y);
                let Some(tile) = state.map.get(c) else {
                    continue;
                };
                if tile.kind != TileKind::Station {
                    continue;
                }
                let station_id = u32::from(tile.m2) | (u32::from(tile.m2_hi) << 8);
                let stop_kind = crate::station::stop_kind_from_m6(tile.m6);
                if stop_kind.has_airport_facility() {
                    imported_airport_tiles
                        .entry(station_id)
                        .or_default()
                        .push(c);
                }
                if stop_kind == StopKind::Dock {
                    imported_dock_tiles.entry(station_id).or_default().push(c);
                }
                if matches!(
                    stop_kind,
                    StopKind::BusStop | StopKind::TruckStop | StopKind::RoadWaypoint
                ) {
                    imported_road_stop_tiles
                        .entry(station_id)
                        .or_default()
                        .push(c);
                }
            }
        }
        for st in &sav.stations {
            let airport_spec = AirportSpecId::from_ottd_airport_type(st.airport_type);
            // Oil rigs are structurally airport + dock stations, but their
            // `StationType::Oilrig` and the special FTA must survive import.
            // The facilities alone cannot distinguish this from a combined
            // airport/dock, so the native `AT_OILRIG` is authoritative.
            let stop_kind =
                if st.facilities & FACIL_AIRPORT != 0 && airport_spec == AirportSpecId::Oilrig {
                    StopKind::OilRig
                } else {
                    stop_kind_from_facilities(st.facilities)
                };
            let mut station = Station::new_with_kind(st.pos, stop_kind);
            station.facilities = st.facilities;
            station.ottd_station_id = Some(st.station_id);
            station.town_id = st.town_id;
            station.owner = crate::company::CompanyId(st.owner);
            station.name = entities::resolve_sav_station_name(st, &state.towns);
            // `BaseStation::string_id` is a 16-bit StringID in the native
            // save.  Keep it as a widened value for NewGRF callbacks; when a
            // legacy/fixture record omitted it, a custom name uses the
            // documented fallback template and an unnamed station uses the
            // vanilla station template.
            station.newgrf_string_id = st.string_id.map_or_else(
                || {
                    if station.name.is_some() {
                        crate::station::STATION_STRING_ID_FALLBACK
                    } else {
                        crate::station::STATION_STRING_ID_DEFAULT
                    }
                },
                u32::from,
            );
            station.build_date = st.build_date;
            station.newgrf_persistent_storage_id = st.airport_persistent_storage_id;
            station.had_vehicle_of_type = u16::from(st.had_vehicle_of_type);
            // `STNN` guarda `VehicleType`, no el subtipo bus/camión/tranvía.
            // El modelo propio sólo necesita distinguir barco para el rating;
            // representar `VEH_ROAD` como bus conserva ese comportamiento y
            // evita inventar una clase que el save nativo no puede expresar.
            station.last_vehicle_type = match st.last_vehicle_type {
                0 => Some(VehicleKind::Train),
                1 => Some(VehicleKind::Bus),
                2 => Some(VehicleKind::Ship),
                3 => Some(VehicleKind::Aircraft),
                _ => None,
            };
            station.time_since_load = st.time_since_load;
            station.time_since_unload = st.time_since_unload;
            // Una misma estación puede combinar tren, bus y aeropuerto. No
            // deducir el aeropuerto del `StopKind`: éste sólo conserva una
            // facilidad principal para la simulación simplificada.
            if st.facilities & FACIL_AIRPORT != 0 {
                let spec = airport_spec;
                let axis_y = airport_axis_y_from_saved_footprint(spec, st.airport_w, st.airport_h);
                station.airport_spec = spec;
                station.airport_origin = st.airport_origin;
                // `STNN.airport_type` keeps the global id for custom
                // `AirportSpec` entries (vanilla occupies 0..=9). Preserve it
                // so the active NewGRF catalog can rehydrate per-tile
                // `AirportTile` graphics after the SAV is loaded.
                station.airport_newgrf_spec_id = (u16::from(st.airport_type) >= NEW_AIRPORT_OFFSET)
                    .then_some(u16::from(st.airport_type));
                station.airport_layout = st.airport_layout;
                station.airport_rotation = st.airport_rotation & 6;
                station.airport_blocks = st.airport_blocks;
                // La huella real ya está en el mapa: `m2` es `StationID` y
                // `m6` codifica `StationType::Airport`. Esto también cubre
                // terminales combinadas tren + bus + avión, cuyo `pos` no es
                // necesariamente el origen del aeropuerto.
                station.airport_tiles = imported_airport_tiles
                    .remove(&st.station_id)
                    .unwrap_or_default();
                // Fallback para fixtures antiguos que no preservan los bytes
                // `m2`/`m6` de estación. Oilrig también es una facilidad
                // aérea, por lo que conserva esta huella para el FTA; sólo su
                // tipo visual se mantiene como estación marítima más abajo.
                if station.airport_tiles.is_empty() {
                    station.airport_tiles = airport_spec_tiles(st.pos, spec, axis_y)
                        .map(|(c, _piece)| c)
                        .collect();
                }
                // El chunk de mapa reconstruido tipa `MP_STATION` genérico;
                // retaguear únicamente los tiles `StationType::Airport`
                // reales. Oilrig comparte la facilidad aérea, pero sus
                // teselas `MP_STATION` deben seguir siendo marítimas para que
                // OpenTTD y el renderer las dibujen sobre agua.
                for &c in &station.airport_tiles {
                    if let Some(mut tile) = state.map.get(c)
                        && tile.kind == TileKind::Station
                        && crate::station::station_type_from_m6(tile.m6) == 1
                    {
                        tile.kind = TileKind::Airport;
                        let _ = state.map.set_tile(c, tile);
                    }
                }
            }
            // Una estación intermodal puede conservar muelles aunque su
            // facilidad principal sea tren, bus o aeropuerto. Oil Rig es la
            // excepción: FACIL_DOCK describe su servicio naval, pero sus
            // piezas de mapa son `StationType::Oilrig`, no una huella Dock.
            if st.facilities & FACIL_DOCK != 0 && stop_kind != StopKind::OilRig {
                let mut physical_tiles = Vec::new();
                for tile in imported_dock_tiles
                    .remove(&st.station_id)
                    .unwrap_or_default()
                {
                    if let Some(footprint) =
                        crate::station::dock_footprint_for_tile(&state.map, tile)
                    {
                        physical_tiles.extend(footprint);
                    } else {
                        // Conserva una pieza legacy o un registro incompleto
                        // para que la estación no pierda su identidad visible.
                        physical_tiles.push(tile);
                    }
                }
                physical_tiles.sort_unstable();
                physical_tiles.dedup();
                station.joined_tiles.extend(
                    physical_tiles
                        .into_iter()
                        .filter(|tile| *tile != station.pos),
                );
            }
            hydrate_sav_station_cargo(
                &mut station,
                &st.cargo,
                &cargo_packets_by_id,
                &station_positions,
                state.climate,
                sav.version,
            );
            // STNN.xy can be a dock, rail platform or another road stop.
            // MAP2 identifies every physical road stop of this station.
            station.joined_tiles.extend(
                imported_road_stop_tiles
                    .remove(&st.station_id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|tile| *tile != station.pos),
            );
            station.joined_tiles.sort_unstable();
            station.joined_tiles.dedup();
            state.stations.push(station);
        }
        hydrate_sav_road_stop_tiles(&mut state, &sav.road_stop_station_data);
        import::hydrate_sav_station_persistent_storage(
            &mut state,
            &sav.stations,
            &sav.persistent_storages,
        );
        import::hydrate_sav_industries(&mut state, &sav.industries, &sav.extras);
        // `INDY.neutral_station` y `Station::industry` son referencias
        // cruzadas en OpenTTD. Reconstituir el enlace después de hidratar
        // ambos pools evita depender del orden de las filas en el save.
        for industry in &state.industries {
            let Some(station_id) = industry.neutral_station_id else {
                continue;
            };
            let industry_id = industry.instance_id;
            if let Some(station) = state
                .stations
                .iter_mut()
                .find(|station| station.ottd_station_id == Some(station_id))
            {
                station.neutral_industry_id = Some(industry_id);
            }
        }
        import::hydrate_sav_industry_persistent_storage(
            &mut state,
            &sav.industries,
            &sav.persistent_storages,
        );
        // `AfterLoadGame()` de OpenTTD reconstruye los campos de granja de
        // saves anteriores a `SLV_32`. Se difiere cuando el save lleva GRF
        // custom para que `IndustryBehaviour::PlantOnBuild` pueda resolverse
        // después de cargar su catálogo; una partida vanilla se puede cerrar
        // aquí mismo sin depender del cliente.
        import::queue_legacy_sav_afterload(&mut state, sav.version, &sav.industries);
        if state
            .newgrf_stack
            .iter()
            .all(|entry| !entry.enabled || entry.is_static)
        {
            import::apply_legacy_sav_afterload(&mut state);
        }
        state.link_graph = sav.link_graph;
        if state.cargo_dist.has_automatic_distribution() {
            state.rebuild_station_flows();
        }
        install_sav_linkgraph_jobs(&mut state, linkgraph_jobs, linkgraph_schedule);
        for v in &sav.vehicles {
            let kind = match v.kind {
                SavVehicleKind::Train => VehicleKind::Train,
                // Pasajeros (cargo 0) → bus; el resto, camión.
                SavVehicleKind::RoadVehicle if v.cargo_type == 0 => VehicleKind::Bus,
                SavVehicleKind::RoadVehicle => VehicleKind::Truck,
                SavVehicleKind::Ship => VehicleKind::Ship,
                SavVehicleKind::Aircraft => VehicleKind::Aircraft,
            };
            let id = v.sav_id;
            if kind == VehicleKind::Aircraft {
                let mut vehicle = Vehicle::new(id, kind, v.pos, v.dest.unwrap_or(v.pos));
                vehicle.owner = crate::company::CompanyId(v.owner);
                vehicle.unit_number = v.unit_number;
                vehicle.name.clone_from(&v.name);
                vehicle.native_engine_type = Some(v.engine_type);
                vehicle.native_sprite_num = v.sprite_num;
                vehicle.acceleration = v.acceleration;
                vehicle.aircraft_mail_capacity = Some(v.aircraft_mail_capacity);
                vehicle.aircraft_mail_cargo = Some(v.aircraft_mail_cargo);
                vehicle.aircraft_mail_age_counter = v.aircraft_mail_age_counter;
                hydrate_sav_packet_list(
                    &mut vehicle.aircraft_mail_packets,
                    &v.aircraft_mail_packet_ids,
                    Some(crate::CargoType::Mail),
                    vehicle.pos,
                    &cargo_packets_by_id,
                    &station_positions,
                );
                if !vehicle.aircraft_mail_packets.is_empty() {
                    vehicle.aircraft_mail_cargo = Some(
                        u16::try_from(vehicle.aircraft_mail_packets.total()).unwrap_or(u16::MAX),
                    );
                }
                vehicle.refit_capacity = v.refit_capacity;
                vehicle.group_id = v.group_id;
                vehicle.next_shared_vehicle_id = v.next_shared_sav_id;
                vehicle.timetable_start =
                    u32::try_from(v.timetable_start.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
                vehicle.current_order_time = v.current_order_time;
                vehicle.timetable_lateness = v.timetable_lateness;
                vehicle.depot_unbunching_last_departure = v.depot_unbunching_last_departure;
                vehicle.depot_unbunching_next_departure = v.depot_unbunching_next_departure;
                vehicle.round_trip_time = v.round_trip_time;
                vehicle.vehicle_flags = v.vehicle_flags;
                vehicle.current_order_state = Some(v.current_order_state);
                vehicle.newgrf_random_bits = v.random_bits;
                vehicle.newgrf_waiting_random_triggers = v.waiting_random_triggers;
                vehicle.last_station_visited = v
                    .last_station_visited
                    .and_then(|station_id| station_positions.get(&station_id).copied());
                vehicle.last_pickup_station = v
                    .last_loading_station
                    .and_then(|station_id| station_positions.get(&station_id).copied());
                vehicle.last_depart_tick =
                    (v.last_loading_tick != 0).then_some(v.last_loading_tick);
                vehicle.service_interval_days = v.service_interval;
                vehicle.reliability = crate::vehicle::reliability_from_openttd(v.reliability);
                vehicle.reliability_spd_dec = v.reliability_spd_dec;
                vehicle.breakdown_ctr = v.breakdown_ctr;
                vehicle.breakdown_delay = v.breakdown_delay;
                vehicle.breakdowns_since_last_service = v.breakdowns_since_last_service;
                vehicle.breakdown_chance = v.breakdown_chance;
                vehicle.profit_this_year = v.profit_this_year;
                vehicle.profit_last_year = v.profit_last_year;
                vehicle.newgrf_day_counter = v.day_counter;
                vehicle.newgrf_tick_counter = v.tick_counter;
                vehicle.running_ticks = v.running_ticks;
                vehicle.build_year = u32::try_from(v.build_year.max(0)).unwrap_or(0);
                vehicle.load_unload_ticks = v.load_unload_ticks;
                vehicle.cargo_paid_for = v.cargo_paid_for;
                vehicle.value = v.value;
                vehicle.timetable_started = v.vehicle_flags & (1 << 3) != 0;
                vehicle.timetable_autofill = v.vehicle_flags & (1 << 4) != 0;
                vehicle.running = v.running;
                vehicle.progress = v.progress;
                vehicle.cur_speed = v.cur_speed;
                vehicle.subspeed = v.subspeed;
                vehicle.motion_counter = v.motion_counter;
                vehicle.direction = v.direction;
                vehicle.cargo_type =
                    import::cargo_from_sav_slot(v.cargo_type, sav.climate, &[], sav.version);
                vehicle.cargo_subtype = v.cargo_subtype;
                vehicle.cargo_age_counter = v.cargo_age_counter;
                hydrate_sav_vehicle_cargo(
                    &mut vehicle,
                    v,
                    &cargo_packets_by_id,
                    &station_positions,
                    sav.climate,
                    sav.version,
                );
                if v.max_age_days != 0 {
                    vehicle.max_age_days = v.max_age_days;
                }
                vehicle.build_tick = state.tick.get().saturating_sub(
                    u64::from(v.age_days) * u64::from(crate::economy::TICKS_PER_DAY),
                );
                vehicle.economy_age_days = v.economy_age_days;
                vehicle.last_service_day = crate::news::calendar_day_index(
                    crate::sav::date::tick_from_packed_calendar_date(v.date_of_last_service),
                );
                vehicle.last_service_newgrf_day = i32::try_from(crate::news::calendar_day_index(
                    crate::sav::date::tick_from_packed_calendar_date(v.date_of_last_service_newgrf),
                ))
                .unwrap_or(i32::MAX);
                // `ENGINE_AIRCRAFT_TRICARIO`/`ENGINE_AIRCRAFT_DAKOTA`: OpenTTD
                // trae IDs vanilla (`engine_type`) que no coinciden con
                // nuestro catálogo; best-effort por `is_helicopter` (subtype).
                vehicle.engine_id = Some(if v.is_helicopter {
                    crate::engine::ENGINE_AIRCRAFT_TRICARIO
                } else {
                    crate::engine::ENGINE_AIRCRAFT_DAKOTA
                });
                let map_w = state.map.dimensions().0;
                let imported_orders = orders::vehicle_orders_from_sav_with_depots(
                    &v.orders,
                    &sav.station_index,
                    &state.depots,
                    kind,
                    map_w,
                );
                if !imported_orders.is_empty() {
                    vehicle.set_vehicle_orders(imported_orders);
                    let last = vehicle.orders.len().saturating_sub(1);
                    vehicle.current_order = v.current_order.min(last);
                    vehicle.cur_implicit_order_index = v.cur_implicit_order_index.min(last);
                }
                // `set_vehicle_orders` normaliza el cursor sub-tile; en un
                // save la posición persistida debe restaurarse después de
                // hidratar las órdenes.
                vehicle.progress = v.progress;
                vehicle.timetable_autofill_samples = vehicle
                    .orders
                    .iter()
                    .map(|order| (order.wait_ticks(), order.travel_ticks()))
                    .collect();
                // OpenTTD puede conservar tiempos en ORDL aunque el vehículo
                // todavía no haya iniciado su horario. Sólo `timetable_start`
                // o el flag nativo `TimetableStarted` hacen que esos tiempos
                // gobiernen el avance; no se debe inferirlo de sus valores.
                vehicle.timetable_active = vehicle.timetable_started
                    || vehicle.timetable_start != 0
                    || v.orders.iter().any(|order| {
                        order.flags
                            & (orders::OTTD_WAIT_TIMETABLED | orders::OTTD_TRAVEL_TIMETABLED)
                            != 0
                    });
                if let Some(target) = sav.station_index.get(&u32::from(v.airport_targetairport)) {
                    vehicle.dest = target.pos;
                }
                vehicle.airport_pos = v.airport_pos;
                vehicle.airport_prev_pos = v.airport_previous_pos;
                vehicle.airport_heading = AirportHeading::from_u8(v.airport_state);
                vehicle.crashed_ctr = v.aircraft_crashed_counter;
                vehicle.aircraft_number_consecutive_turns = v.aircraft_number_consecutive_turns;
                vehicle.aircraft_turn_counter = v.aircraft_turn_counter;
                vehicle.aircraft_flags = v.aircraft_flags;
                vehicle.aircraft_rotor_speed = v.aircraft_rotor_speed;
                vehicle.airport_sub_x = v.x_pos;
                vehicle.airport_sub_y = v.y_pos;
                vehicle.airport_subpos_valid = true;
                vehicle.z_pos = Some(i16::try_from(v.z_pos).unwrap_or_else(|_| {
                    if v.z_pos.is_negative() {
                        i16::MIN
                    } else {
                        i16::MAX
                    }
                }));
                if let Some(max_speed) = engine::vanilla_aircraft_cached_max_speed(v.engine_type) {
                    vehicle.cached_max_speed = max_speed;
                }
                vehicle.aircraft_phase =
                    aircraft_phase_from_airport_heading(vehicle.airport_heading);
                // El save no persiste el motor FTA como tal: si el avión está
                // en/entrando a un aeropuerto (heading ≠ vuelo libre), asumimos
                // control FTA activo, que es el caso relevante para este oráculo.
                vehicle.airport_fta_active = true;
                // El save no persiste el contador de espera (`aircraft_phase_ticks`);
                // aproximar el dwell restante del nodo actual por sus flags, para
                // que el FSM MVP no complete el nodo instantáneamente al primer tick.
                vehicle.aircraft_phase_ticks = state
                    .stations
                    .iter()
                    .find(|s| s.covers_tile(vehicle.pos))
                    .and_then(|s| crate::airport_fta::fta_profile_for_spec(s.airport_spec))
                    .and_then(|p| {
                        p.moving_data
                            .get(usize::from(vehicle.airport_pos))
                            .map(|md| md.flags)
                    })
                    .map_or(0, |flags| {
                        if flags
                            & (crate::airport_fta::FLAG_TAKEOFF
                                | crate::airport_fta::FLAG_HELI_RAISE)
                            != 0
                        {
                            12
                        } else {
                            0
                        }
                    });
                state.vehicles.push(vehicle);
                continue;
            }
            let mut vehicle = Vehicle::new(id, kind, v.pos, v.dest.unwrap_or(v.pos));
            vehicle.owner = crate::company::CompanyId(v.owner);
            vehicle.unit_number = v.unit_number;
            vehicle.name.clone_from(&v.name);
            vehicle.native_engine_type = Some(v.engine_type);
            vehicle.native_cargo_capacity =
                (kind == VehicleKind::Train).then_some(u32::from(v.cargo_capacity));
            vehicle.native_sprite_num = v.sprite_num;
            vehicle.acceleration = v.acceleration;
            vehicle.refit_capacity = v.refit_capacity;
            vehicle.group_id = v.group_id;
            vehicle.next_shared_vehicle_id = v.next_shared_sav_id;
            vehicle.timetable_start =
                u32::try_from(v.timetable_start.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
            vehicle.current_order_time = v.current_order_time;
            vehicle.timetable_lateness = v.timetable_lateness;
            vehicle.depot_unbunching_last_departure = v.depot_unbunching_last_departure;
            vehicle.depot_unbunching_next_departure = v.depot_unbunching_next_departure;
            vehicle.round_trip_time = v.round_trip_time;
            vehicle.vehicle_flags = v.vehicle_flags;
            vehicle.current_order_state = Some(v.current_order_state);
            vehicle.newgrf_random_bits = v.random_bits;
            vehicle.newgrf_waiting_random_triggers = v.waiting_random_triggers;
            vehicle.last_station_visited = v
                .last_station_visited
                .and_then(|station_id| station_positions.get(&station_id).copied());
            vehicle.last_pickup_station = v
                .last_loading_station
                .and_then(|station_id| station_positions.get(&station_id).copied());
            vehicle.last_depart_tick = (v.last_loading_tick != 0).then_some(v.last_loading_tick);
            vehicle.service_interval_days = v.service_interval;
            vehicle.reliability = crate::vehicle::reliability_from_openttd(v.reliability);
            vehicle.reliability_spd_dec = v.reliability_spd_dec;
            vehicle.breakdown_ctr = v.breakdown_ctr;
            vehicle.breakdown_delay = v.breakdown_delay;
            vehicle.breakdowns_since_last_service = v.breakdowns_since_last_service;
            vehicle.breakdown_chance = v.breakdown_chance;
            vehicle.profit_this_year = v.profit_this_year;
            vehicle.profit_last_year = v.profit_last_year;
            vehicle.newgrf_day_counter = v.day_counter;
            vehicle.newgrf_tick_counter = v.tick_counter;
            vehicle.running_ticks = v.running_ticks;
            vehicle.build_year = u32::try_from(v.build_year.max(0)).unwrap_or(0);
            vehicle.load_unload_ticks = v.load_unload_ticks;
            vehicle.cargo_paid_for = v.cargo_paid_for;
            vehicle.value = v.value;
            vehicle.timetable_started = v.vehicle_flags & (1 << 3) != 0;
            vehicle.timetable_autofill = v.vehicle_flags & (1 << 4) != 0;
            vehicle.running = v.running;
            vehicle.progress = v.progress;
            vehicle.motion_counter = v.motion_counter;
            vehicle.cur_speed = v.cur_speed;
            vehicle.subspeed = v.subspeed;
            vehicle.direction = v.direction;
            vehicle.cargo = u32::from(v.cargo);
            vehicle.cargo_subtype = v.cargo_subtype;
            vehicle.cargo_age_counter = v.cargo_age_counter;
            if v.max_age_days != 0 {
                vehicle.max_age_days = v.max_age_days;
            }
            vehicle.build_tick = state
                .tick
                .get()
                .saturating_sub(u64::from(v.age_days) * u64::from(crate::economy::TICKS_PER_DAY));
            vehicle.economy_age_days = v.economy_age_days;
            vehicle.last_service_day = crate::news::calendar_day_index(
                crate::sav::date::tick_from_packed_calendar_date(v.date_of_last_service),
            );
            vehicle.last_service_newgrf_day = i32::try_from(crate::news::calendar_day_index(
                crate::sav::date::tick_from_packed_calendar_date(v.date_of_last_service_newgrf),
            ))
            .unwrap_or(i32::MAX);
            if matches!(kind, VehicleKind::Bus | VehicleKind::Truck) {
                vehicle.road_x = v.x_pos;
                vehicle.road_y = v.y_pos;
                vehicle.road_pos_valid = true;
                vehicle.z_pos = Some(i16::try_from(v.z_pos).unwrap_or_else(|_| {
                    if v.z_pos.is_negative() {
                        i16::MIN
                    } else {
                        i16::MAX
                    }
                }));
                vehicle.road_state = v.road_state;
                vehicle.road_gv_flags = v.road_gv_flags;
                vehicle.road_path.clone_from(&v.road_path);
                vehicle.frame = v.road_frame;
                vehicle.blocked_ctr = v.road_blocked_ctr;
                vehicle.overtaking = v.road_overtaking;
                vehicle.overtaking_ctr = v.road_overtaking_ctr;
                vehicle.crashed_ctr = v.road_crashed_ctr;
                vehicle.reverse_ctr = v.road_reverse_ctr;
            }
            if kind == VehicleKind::Ship {
                vehicle.ship_state = v.ship_state;
                vehicle.ship_rotation = v.ship_rotation;
                vehicle.ship_flags = v.ship_flags;
                vehicle.ship_path.clone_from(&v.ship_path);
                vehicle.ship_track = v.ship_track;
                // `Ship::state` is authoritative when it contains a regular
                // TrackBits value. `ship_track` remains the projection used
                // by the Rust controller for special states (depot/wormhole).
                vehicle.ship_pos_valid = true;
                vehicle.ship_x = v.x_pos;
                vehicle.ship_y = v.y_pos;
                vehicle.z_pos = Some(i16::try_from(v.z_pos).unwrap_or_else(|_| {
                    if v.z_pos.is_negative() {
                        i16::MIN
                    } else {
                        i16::MAX
                    }
                }));
                vehicle.ship_tick_counter = v.tick_counter;
                // `VEHS` sólo conserva el EngineID nativo. Resolverlo antes
                // del primer tick selecciona el catálogo correcto para
                // callbacks/carga; reconstruir la caché de velocidad replica
                // `Ship::UpdateCache`, que no tiene una columna propia en SAV.
                if let Some(candidate) = engine::catalog_engine_id_for_native_in(
                    v.engine_type,
                    &engine_mappings,
                    &state.engine_catalog,
                ) && crate::engine::engine_by_id(candidate)
                    .is_some_and(|engine| engine.kind == VehicleKind::Ship)
                {
                    vehicle.engine_id = Some(candidate);
                }
                if let Some(max_speed) = engine::vanilla_ship_cached_max_speed(v.engine_type) {
                    vehicle.cached_max_speed = max_speed;
                }
            }
            vehicle.cargo_type =
                import::cargo_from_sav_slot(v.cargo_type, sav.climate, &[], sav.version);
            hydrate_sav_vehicle_cargo(
                &mut vehicle,
                v,
                &cargo_packets_by_id,
                &station_positions,
                sav.climate,
                sav.version,
            );
            if matches!(kind, VehicleKind::Bus | VehicleKind::Truck)
                && let Some(candidate) = vanilla_road_engine_id(v.engine_type, kind)
                && let Some(engine) = crate::engine::engine_by_id(candidate)
            {
                vehicle.engine_id = Some(candidate);
                if engine.capacity > 0 {
                    vehicle.capacity = engine.capacity;
                }
            }
            if v.cargo_capacity > 0 {
                vehicle.capacity = u32::from(v.cargo_capacity);
            }
            if kind == VehicleKind::Train {
                // `cargo_cap` es la capacidad efectiva de esta unidad, no la
                // suma del consist. La cabeza se agregará después, al
                // reconstruir `next_unit`; conservar aquí el valor permite
                // que los vagones importados mantengan refits/capacidades
                // custom aunque su EngineID se resuelva al fallback goods.
                vehicle.capacity = u32::from(v.cargo_capacity);
                vehicle.train_crash_anim_pos = v.train_crash_anim_pos;
                vehicle.force_proceed = v.train_force_proceed != 0;
                vehicle.train_track = v.train_track;
                if v.train_track == 1 << 6
                    && let Some(end) = crate::train_movement::rail_span_end(&state.map, vehicle.pos)
                {
                    // VEHS.tile sigue en la rampa, pero x_pos/y_pos ya avanzaron.
                    let at = TileCoord::new(v.x_pos.div_euclid(16), v.y_pos.div_euclid(16));
                    let (dx, dy) = crate::map::diag_dir_offset(v.direction >> 1);
                    let offset = vehicle
                        .pos
                        .x
                        .abs_diff(at.x)
                        .saturating_add(vehicle.pos.y.abs_diff(at.y));
                    if let Ok(offset) = u16::try_from(offset)
                        && u32::from(offset)
                            < vehicle
                                .pos
                                .x
                                .abs_diff(end.x)
                                .saturating_add(vehicle.pos.y.abs_diff(end.y))
                        && vehicle.pos.x + dx * i32::from(offset) == at.x
                        && vehicle.pos.y + dy * i32::from(offset) == at.y
                    {
                        vehicle.train_span_offset = offset;
                    }
                }
                // La máscara reservada para Track::Depot indica que la
                // unidad todavía no recibió autorización para salir.
                if v.train_track == 1 << 7
                    && state.map.get_kind(vehicle.pos) == Some(crate::TileKind::RailDepot)
                {
                    vehicle.depot_leave_cleared = false;
                }
                vehicle.train_flags = v.train_flags;
                vehicle.train_gv_flags = v.train_gv_flags;
                vehicle.wait_counter = u32::from(v.train_wait_counter);
                vehicle.rail_pixel = rail_pixel_from_openttd_pos(v.x_pos, v.y_pos, v.direction);
                // `Vehicle::new` instala un motor vanilla por defecto. No
                // conservarlo cuando el EngineID nativo es custom: de lo
                // contrario un NewGRF ausente se convertiría silenciosamente
                // en Kirby y perdería su capacidad local persistida.
                vehicle.engine_id = None;
                if let Some(candidate) = vanilla_train_engine_id(v.engine_type)
                    && crate::engine::engine_by_id(candidate).is_some()
                {
                    vehicle.engine_id = Some(candidate);
                }
            }
            if v.is_wagon && kind == VehicleKind::Train {
                vehicle.engine_id = Some(crate::engine::ENGINE_WAGON_GOODS);
                vehicle.running = false;
                state.vehicles.push(vehicle);
                continue;
            }
            let map_w = state.map.dimensions().0;
            let imported_orders = orders::vehicle_orders_from_sav_with_depots(
                &v.orders,
                &sav.station_index,
                &state.depots,
                kind,
                map_w,
            );
            if !imported_orders.is_empty() {
                vehicle.set_vehicle_orders(imported_orders);
                let last = vehicle.orders.len().saturating_sub(1);
                vehicle.current_order = v.current_order.min(last);
                vehicle.cur_implicit_order_index = v.cur_implicit_order_index.min(last);
                reconcile_imported_vehicle_position(&state.map, &state.stations, &mut vehicle);
            }
            vehicle.timetable_autofill_samples = vehicle
                .orders
                .iter()
                .map(|order| (order.wait_ticks(), order.travel_ticks()))
                .collect();
            // OpenTTD puede conservar tiempos en ORDL aunque el vehículo
            // todavía no haya iniciado su horario. Sólo `timetable_start`
            // o el flag nativo `TimetableStarted` hacen que esos tiempos
            // gobiernen el avance; no se debe inferirlo de sus valores.
            vehicle.timetable_active = vehicle.timetable_started
                || vehicle.timetable_start != 0
                || v.orders.iter().any(|order| {
                    order.flags & (orders::OTTD_WAIT_TIMETABLED | orders::OTTD_TRAVEL_TIMETABLED)
                        != 0
                });
            // `set_vehicle_orders` reinicia progreso para comandos nuevos, pero
            // al importar debe conservar exactamente el estado sub-tesela del save.
            vehicle.progress = v.progress;
            if kind == VehicleKind::Train {
                vehicle.rail_pixel = rail_pixel_from_openttd_pos(v.x_pos, v.y_pos, v.direction);
                // Una cabecera guardada en OT_LOADING ya llegó a la estación.
                // No arrancar hacia la misma parada antes de terminar la visita.
                if v.current_order_state.order_type & 0x0f == 3
                    && vehicle.running
                    && vehicle.cur_speed == 0
                    && vehicle
                        .current_order_ref()
                        .is_some_and(|o| o.is_station_like())
                    && vehicle.last_station_visited
                        == vehicle.current_order_ref().map(|o| o.destination())
                {
                    vehicle.awaiting_load_window = true;
                }
            }
            state.vehicles.push(vehicle);
        }

        // La tabla sparse `VEHS` puede intercalar unidades de distintos
        // vehículos. Reconstruir el consist por `Vehicle::next`, no por el
        // orden de las filas: tratar un vagón huérfano como cabeza dispara PBS
        // y routing como si fuesen cientos de trenes adicionales.
        let slots_by_sav_id: HashMap<u32, usize> = state
            .vehicles
            .iter()
            .enumerate()
            .map(|(slot, vehicle)| (vehicle.id, slot))
            .collect();
        for v in &sav.vehicles {
            if v.kind != SavVehicleKind::Train {
                continue;
            }
            let Some(next_sav_id) = v.next_sav_id else {
                continue;
            };
            let (Some(&from), Some(&to)) = (
                slots_by_sav_id.get(&v.sav_id),
                slots_by_sav_id.get(&next_sav_id),
            ) else {
                continue;
            };
            if from == to
                || state.vehicles[from].kind != VehicleKind::Train
                || state.vehicles[to].kind != VehicleKind::Train
                || state.vehicles[from].next_unit.is_some()
                || state.vehicles[to].prev_unit.is_some()
            {
                continue;
            }
            let (from_id, to_id) = (state.vehicles[from].id, state.vehicles[to].id);
            state.vehicles[from].next_unit = Some(to_id);
            state.vehicles[to].prev_unit = Some(from_id);
        }

        // ReserveConsist owns pending MTA_LOAD at the front's current
        // station. Native wagon records need not carry that front-only ID.
        for slot in 0..state.vehicles.len() {
            if state.vehicles[slot].cargo_packets.reserved_count() == 0
                || state.vehicles[slot]
                    .cargo_packets
                    .reservation_station
                    .is_some()
            {
                continue;
            }
            let mut front = slot;
            for _ in 0..256 {
                let Some(previous) = state.vehicles[front].prev_unit else {
                    break;
                };
                let Some(&previous_slot) = slots_by_sav_id.get(&previous) else {
                    break;
                };
                front = previous_slot;
            }
            if let Some(station) = state.vehicles[front].last_station_visited {
                let cargo = state.vehicles[slot].cargo_type;
                state.vehicles[slot].cargo_packets.reservation_station = Some(station);
                state.vehicles[slot].cargo_packets.reservation_cargo = cargo;
            }
        }
        reconcile_sav_vehicle_cargo_reservations(&mut state);

        // `GVSF_MULTIHEADED` no crea por sí solo una unidad extra en el
        // runtime: el par se representa con `other_multiheaded_part`, además
        // de la cadena `next`/`prev`. Rehidratar ambos enlaces después de
        // reconstruir la cadena permite conservar potencia, costes y las
        // restricciones de acoplamiento de las cabinas duales.
        for front in sav.vehicles.iter().filter(|vehicle| {
            vehicle.kind == SavVehicleKind::Train
                && vehicle.is_multiheaded
                && !vehicle.is_rear_dualheaded
        }) {
            let Some(rear_sav_id) = front.next_sav_id else {
                continue;
            };
            let Some(rear) = sav
                .vehicles
                .iter()
                .find(|vehicle| vehicle.sav_id == rear_sav_id && vehicle.is_rear_dualheaded)
            else {
                continue;
            };
            let (Some(&front_slot), Some(&rear_slot)) = (
                slots_by_sav_id.get(&front.sav_id),
                slots_by_sav_id.get(&rear.sav_id),
            ) else {
                continue;
            };
            let (front_id, rear_id) = (state.vehicles[front_slot].id, state.vehicles[rear_slot].id);
            if state.vehicles[front_slot].next_unit != Some(rear_id)
                || state.vehicles[rear_slot].prev_unit != Some(front_id)
            {
                continue;
            }
            state.vehicles[front_slot].other_multiheaded_part = Some(rear_id);
            state.vehicles[rear_slot].other_multiheaded_part = Some(front_id);
        }

        // Fallback para saves antiguos que no traen la referencia `next`.
        // Solo enlaza el bloque contiguo de trenes, sin inventar conexiones a
        // través de una fila de otro vehículo.
        let mut fallback_head: Option<u32> = None;
        for v in &sav.vehicles {
            if v.kind != SavVehicleKind::Train {
                fallback_head = None;
                continue;
            }
            let Some(&slot) = slots_by_sav_id.get(&v.sav_id) else {
                continue;
            };
            if !v.is_wagon {
                fallback_head = Some(v.sav_id);
                continue;
            }
            if state.vehicles[slot].prev_unit.is_some() {
                continue;
            }
            if let Some(head) = fallback_head {
                let _ = crate::train_consist::attach_wagon(&mut state.vehicles, head, v.sav_id);
            }
        }

        let train_heads: Vec<u32> = state
            .vehicles
            .iter()
            .filter(|vehicle| vehicle.kind == VehicleKind::Train && vehicle.is_consist_head())
            .map(|vehicle| vehicle.id)
            .collect();
        for head in train_heads {
            // VEHS aporta las posiciones de las unidades en orden de marcha.
            // Recuperar el tramo recorrido antes de proyectar los vagones.
            // Dentro de un túnel la tesela es la boca y no el píxel ocupado.
            let Some(&head_slot) = slots_by_sav_id.get(&head) else {
                continue;
            };
            let mut slot = head_slot;
            let mut previous = state.vehicles[head_slot].pos;
            for _ in 0..256 {
                let Some(&next) = state.vehicles[slot]
                    .next_unit
                    .and_then(|id| slots_by_sav_id.get(&id))
                else {
                    break;
                };
                slot = next;
                let pos = state.vehicles[slot].pos;
                if pos != previous {
                    state.vehicles[head_slot].rail_tile_history.push_back(pos);
                    previous = pos;
                }
            }
            // La cola no tiene otro vagón detrás que indique por dónde entró.
            // Sin ese dato, la última pieza corta se prolongaría como recta.
            let tail = &state.vehicles[slot];
            if slot != head_slot
                && tail.direction & 1 == 0
                && crate::map::rail_traversal_bits(&state.map, tail.pos) & tail.train_track != 0
                && let Some(enter) =
                    crate::train_movement::entry_for_train_heading(tail.train_track, tail.direction)
            {
                let (dx, dy) = crate::map::diag_dir_offset(enter >> 1);
                let older = TileCoord::new(tail.pos.x - dx, tail.pos.y - dy);
                if state.map.get(older).is_some() {
                    state.vehicles[head_slot].rail_tile_history.push_back(older);
                }
            }
            crate::train_consist::consist_changed_with_map_and_catalog_and_cargo_with_freight_multiplier_and_wagon_speed_limits(
                &mut state.vehicles,
                head,
                Some(&state.map),
                &state.engine_catalog,
                &state.cargo_spec_catalog,
                state.freight_trains,
                state.construction.wagon_speed_limits,
            );
        }

        // En saves modernos `VEHS.common.orders` es una referencia al pool
        // `ORDL`, no una copia inline. Agrupar por ese índice vuelve a
        // materializar la identidad de shared orders que el parser ya había
        // usado para obtener el contenido de la lista.
        // Native OrderList::Iterate visits pool IDs in ascending order.
        // Preserve that order in the persisted vector and canonical hash.
        let mut shared_vehicle_ids: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for vehicle in &sav.vehicles {
            if let Some(order_list_id) = vehicle.order_list_id {
                shared_vehicle_ids
                    .entry(order_list_id)
                    .or_default()
                    .push(vehicle.sav_id);
            }
        }
        for (order_list_id, sav_ids) in shared_vehicle_ids {
            let Some(first_id) = sav_ids.first().copied() else {
                continue;
            };
            let Some(orders) = state
                .vehicles
                .iter()
                .find(|vehicle| vehicle.id == first_id)
                .filter(|vehicle| !vehicle.orders.is_empty())
                .map(|vehicle| vehicle.orders.clone())
            else {
                continue;
            };
            state
                .shared_order_lists
                .push(crate::shared_orders::SharedOrderList {
                    id: order_list_id,
                    orders,
                });
            for vehicle in &mut state.vehicles {
                if sav_ids.contains(&vehicle.id) {
                    vehicle.shared_order_id = Some(order_list_id);
                }
            }
        }

        // `CAPY.front` guarda una referencia sparse del pool `VEHS`, mientras
        // que el runtime trabaja con el id lógico que conserva cada
        // `Vehicle`. Resolver este enlace una vez al importar permite que los
        // pagos activos sigan acumulándose durante la descarga; el writer
        // vuelve a traducirlo al índice sparse al exportar.
        for payment in &mut state.cargo_payments {
            if payment.front_vehicle_id.is_none()
                && let Some(front_ref) = payment.front_vehicle_ref
                && state.vehicles.iter().any(|vehicle| vehicle.id == front_ref)
            {
                payment.front_vehicle_id = Some(front_ref);
            }
        }
        if (dept_raw_chunk.is_some()
            || vehs_raw_chunk.is_some()
            || ordl_raw_chunk.is_some()
            || stnn_raw_chunk.is_some()
            || city_raw_chunk.is_some()
            || indy_raw_chunk.is_some()
            || ibld_raw_chunk.is_some()
            || itbl_raw_chunk.is_some()
            || pats_raw_chunk.is_some()
            || ecmy_raw_chunk.is_some()
            || capy_raw_chunk.is_some()
            || plyr_raw_chunk.is_some()
            || grps_raw_chunk.is_some()
            || ernw_raw_chunk.is_some()
            || lgrp_raw_chunk.is_some()
            || ngrf_raw_chunk.is_some()
            || date_raw_chunk.is_some()
            || cargo_pool_raw_chunk.is_some())
            && let Ok(records) = write::semantic_table_records(&state)
        {
            state.sav_table_passthrough = Some(SavTablePassthrough {
                dept_chunk: dept_raw_chunk,
                dept_semantic_records: records.dept,
                vehs_chunk: vehs_raw_chunk,
                vehs_semantic_records: records.vehs,
                ordl_chunk: ordl_raw_chunk,
                ordl_semantic_records: records.ordl,
                stnn_chunk: stnn_raw_chunk,
                stnn_semantic_records: records.stnn,
                city_chunk: city_raw_chunk,
                city_semantic_records: records.city,
                indy_chunk: indy_raw_chunk,
                indy_semantic_records: records.indy,
                ibld_chunk: ibld_raw_chunk,
                ibld_semantic_records: records.ibld,
                itbl_chunk: itbl_raw_chunk,
                itbl_semantic_records: records.itbl,
                pats_chunk: pats_raw_chunk,
                pats_semantic_records: records.pats,
                ecmy_chunk: ecmy_raw_chunk,
                ecmy_semantic_records: records.ecmy,
                capy_chunk: capy_raw_chunk,
                capy_semantic_records: records.capy,
                plyr_chunk: plyr_raw_chunk,
                plyr_semantic_records: records.plyr,
                grps_chunk: grps_raw_chunk,
                grps_semantic_records: records.grps,
                ernw_chunk: ernw_raw_chunk,
                ernw_semantic_records: records.ernw,
                lgrp_chunk: lgrp_raw_chunk,
                lgrp_semantic_records: records.lgrp,
                ngrf_chunk: ngrf_raw_chunk,
                ngrf_semantic_records: records.ngrf,
                date_chunk: date_raw_chunk,
                date_semantic_records: records.date,
                capa_chunk: cargo_pool_raw_chunk,
                capa_semantic_records: records.capa,
            });
        }
        // El decodificador de órdenes no conoce la huella del mapa al leer
        // `ORDL`. Reaplicar la regla de `Depot::xy` al final cubre saves
        // nativos/legacy que hayan guardado una sección naval opuesta.
        state.sanitize_all_vehicle_orders();
        state
    }
}

/// Reaplica el estado de `ENGN` después de reconstruir el catálogo de motores.
///
/// La primera llamada ocurre durante `from_sav_game`, cuando sólo existe el
/// catálogo vanilla. El cliente vuelve a invocarla después de cargar Action0
/// para que `EIDS` pueda resolver también motores `NewGRF` por `(GRFID, local)`,
/// sin inventar IDs cuando el GRF no está instalado.
pub(crate) fn rehydrate_sav_engine_pool(state: &mut GameState) {
    let engine_states = engine::states_from_opaque(&state.sav_opaque_chunks);
    let engine_mappings = engine::mappings_from_opaque(&state.sav_opaque_chunks);
    engine::hydrate_state_from_pool(state, &engine_states, &engine_mappings);
}

/// Reenlaza los vehículos importados después de que el catálogo `NewGRF` ya
/// fue reconstruido desde el stack activo.
pub(crate) fn rehydrate_sav_vehicle_engines(state: &mut GameState) -> usize {
    engine::rehydrate_sav_vehicle_engines(state)
}

/// Rehidrata los jobs que `OpenTTD` dejó entre `SpawnNext` y `JoinNext`.
///
/// `LGRS.running` es autoritativo para el orden de integración. Si el chunk
/// falta o no contiene referencias, se usa el orden estable del pool `LGRJ`;
/// referencias imposibles se descartan sin abortar la carga completa.
fn install_sav_linkgraph_jobs(
    state: &mut GameState,
    jobs: Vec<linkgraph::SavLinkGraphJob>,
    schedule: linkgraph::SavLinkGraphSchedule,
) {
    if jobs.is_empty() {
        return;
    }
    let mut by_pool: BTreeMap<u32, linkgraph::SavLinkGraphJob> =
        jobs.into_iter().map(|job| (job.pool_index, job)).collect();
    let order = if schedule.chunk_present {
        schedule.running
    } else {
        let mut fallback = by_pool.keys().copied().collect::<Vec<_>>();
        fallback.sort_by_key(|pool_index| {
            (
                by_pool
                    .get(pool_index)
                    .map_or(u16::MAX, |job| job.graph_index),
                *pool_index,
            )
        });
        fallback
    };
    let mut grouped: BTreeMap<u32, Vec<(crate::cargo::CargoType, crate::cargodist::parity::Job)>> =
        BTreeMap::new();
    for pool_index in order {
        let Some(job) = by_pool.remove(&pool_index) else {
            continue;
        };
        grouped
            .entry(job.join_date)
            .or_default()
            .push((job.cargo, job.job));
    }
    for (join_date, jobs) in grouped {
        if !jobs.is_empty() {
            state
                .runtime
                .pending_linkgraph_jobs
                .push(crate::game_state::PendingLinkGraphJob::new(join_date, jobs));
        }
    }
    state.prepare_cargo_routing_after_load();
}

fn normalize_company_yearly_expenses(values: &[i64]) -> Vec<i64> {
    let mut normalized = vec![0; crate::company::COMPANY_YEARLY_EXPENSES_COUNT];
    for (target, source) in normalized.iter_mut().zip(values) {
        *target = *source;
    }
    normalized
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn rebuild_town_caches_counts_multitile_house_once_from_its_north_part() {
        let mut map = Map::new_flat(8, 8, 0);
        let town_id = 7;
        let single = TileCoord::new(1, 1);
        let multi_north = TileCoord::new(3, 1);
        let multi_part = TileCoord::new(4, 1);
        for (tile, house_id) in [(single, 6), (multi_north, 7), (multi_part, 8)] {
            map.set_completed_house(tile, house_id, 0)
                .expect("house inside map");
            map.set_house_town_id(tile, town_id)
                .expect("town house inside map");
        }
        let mut towns = vec![Town {
            id: town_id,
            ..Town::default()
        }];

        rebuild_town_populations(&map, &mut towns);

        assert!(house_is_north_part(7));
        assert!(!house_is_north_part(8));
        assert_eq!(towns[0].num_houses, 2);
        assert_eq!(
            towns[0].population,
            u32::from(house_spec_population(6))
                + u32::from(house_spec_population(7))
                + u32::from(house_spec_population(8)),
        );
        assert_ne!(towns[0].squared_town_zone_radius, [0; 5]);
    }

    #[test]
    fn imported_linkgraph_jobs_resume_in_lgrs_running_order() {
        let job = crate::cargodist::parity::Job::new(
            vec![
                crate::cargodist::parity::BaseNode {
                    station: 10,
                    x: 1,
                    y: 1,
                    supply: 4,
                    demand: 0,
                },
                crate::cargodist::parity::BaseNode {
                    station: 11,
                    x: 2,
                    y: 1,
                    supply: 0,
                    demand: 4,
                },
            ],
            vec![vec![], vec![]],
            crate::cargodist::parity::LinkGraphSettings::default(),
        );
        let mut state = GameState::from_map(Map::new_flat(8, 8, 0));
        install_sav_linkgraph_jobs(
            &mut state,
            vec![linkgraph::SavLinkGraphJob {
                pool_index: 5,
                join_date: 123,
                graph_index: 2,
                cargo: crate::CargoType::Coal,
                job,
            }],
            linkgraph::SavLinkGraphSchedule {
                chunk_present: true,
                schedule: vec![2],
                running: vec![5],
            },
        );
        assert_eq!(state.runtime.pending_linkgraph_jobs.len(), 1);
        let pending = &state.runtime.pending_linkgraph_jobs[0];
        assert_eq!(pending.join_date, 123);
        assert_eq!(pending.jobs.len(), 1);
        assert_eq!(pending.jobs[0].0, crate::CargoType::Coal);
        assert_eq!(pending.jobs[0].1.nodes[0].station, 10);
    }

    #[test]
    fn maps_supported_vanilla_road_engine_ids_to_catalog_chassis() {
        assert_eq!(
            vanilla_road_engine_id(117, VehicleKind::Bus),
            Some(crate::engine::ENGINE_BUS_HEREFORD)
        );
        assert_eq!(
            vanilla_road_engine_id(138, VehicleKind::Truck),
            Some(crate::engine::ENGINE_TRUCK_BALOGH_GOODS)
        );
        assert_eq!(
            vanilla_road_engine_id(164, VehicleKind::Truck),
            Some(crate::engine::ENGINE_TRUCK_GOSS_GOODS)
        );
        assert_eq!(vanilla_road_engine_id(116, VehicleKind::Truck), None);
    }

    fn empty_sav(version: u16, map: Map) -> SavGame {
        SavGame {
            version,
            map,
            extras: OttdmapExtras::default(),
            stations: Vec::new(),
            signs: Vec::new(),
            rail_type_labels: Vec::new(),
            road_type_labels: Vec::new(),
            depots: Vec::new(),
            towns: Vec::new(),
            town_persistent_storage_ids: HashMap::new(),
            industries: Vec::new(),
            persistent_storages: Vec::new(),
            cargo_packets: Vec::new(),
            cargo_payments: Vec::new(),
            vehicles: Vec::new(),
            companies: Vec::new(),
            money: None,
            company_colour: None,
            station_index: HashMap::new(),
            road_stop_station_data: HashMap::new(),
            game_time: None,
            random_state: None,
            link_graph: LinkGraphStats::default(),
            linkgraph_jobs: Vec::new(),
            linkgraph_schedule: linkgraph::SavLinkGraphSchedule::default(),
            cargo_dist: crate::flow_stat::CargoDistSettings::default(),
            climate: crate::Climate::Temperate,
            snow_line_height: crate::world_gen::DEF_SNOW_LINE_HEIGHT,
            construction: crate::ConstructionSettings::default(),
            pathfinding: crate::PathfindingSettings::default(),
            train_acceleration_model: crate::engine::TrainAccelerationModel::Realistic,
            freight_trains: 1,
            road_vehicle_acceleration_model: crate::engine::RoadVehicleAccelerationModel::Realistic,
            station_noise_level: false,
            serve_neutral_industries: true,
            vehicle_breakdowns: 2,
            selectgoods: true,
            no_servicing_if_no_breakdowns: true,
            subsidy_duration: 1,
            subsidy_multiplier: 1,
            disasters_enabled: true,
            town_council_tolerance: crate::town::TownCouncilTolerance::default(),
            using_wallclock_units: false,
            economy_type: crate::economy::EconomyType::default(),
            town_growth_rate: crate::town::DEFAULT_TOWN_GROWTH_RATE_SETTING,
            inflation_enabled: true,
            recessions_enabled: false,
            global_economy: crate::economy::GlobalEconomy::new(),
            industry_builder: crate::industry_builder::IndustryBuildData::new(),
            vehicle_groups: Vec::new(),
            autoreplace_rules: Vec::new(),
            newgrf_stack: Vec::new(),
            objects: Vec::new(),
            dept_raw_chunk: None,
            object_mappings: Vec::new(),
            vehs_raw_chunk: None,
            ordl_raw_chunk: None,
            stnn_raw_chunk: None,
            city_raw_chunk: None,
            indy_raw_chunk: None,
            ibld_raw_chunk: None,
            itbl_raw_chunk: None,
            pats_raw_chunk: None,
            ecmy_raw_chunk: None,
            capy_raw_chunk: None,
            plyr_raw_chunk: None,
            grps_raw_chunk: None,
            ernw_raw_chunk: None,
            lgrp_raw_chunk: None,
            ngrf_raw_chunk: None,
            date_raw_chunk: None,
            capa_raw_chunk: None,
            opaque_chunks: Vec::new(),
        }
    }

    #[test]
    fn from_sav_game_copies_anit_house_animation_order_without_consuming_rng() {
        let first = TileCoord::new(2, 2);
        let second = TileCoord::new(5, 5);
        let newgrf = TileCoord::new(3, 4);
        let mut map = Map::new_flat(8, 8, 0);
        for coord in [first, second] {
            map.set_completed_house(coord, 4, 0)
                .expect("large office inside map");
        }
        map.set_completed_house(newgrf, crate::house_spec::NEW_HOUSE_OFFSET, 0)
            .expect("NewGRF house inside map");
        let random_state = [0x1234_5678, 0x9abc_def0];
        let mut sav = empty_sav(358, map);
        sav.random_state = Some(random_state);

        let mut anit_record = Vec::new();
        table::tests::write_gamma(3, &mut anit_record);
        for coord in [second, newgrf, first] {
            let tile_index = crate::map::coord_to_linear_index(coord, 8)
                .expect("office has an OpenTTD tile index");
            anit_record.extend_from_slice(&tile_index.to_be_bytes());
        }
        sav.opaque_chunks.push(SavOpaqueChunk {
            name: *b"ANIT",
            ch_type: chunks::CH_TABLE,
            body: table::tests::build_table_body(&[(0x16, "tiles")], &[anit_record]),
        });

        let state = GameState::from_sav_game(sav);
        assert_eq!(state.active_house_animations, vec![second, newgrf, first]);
        assert_eq!(state.random.state, random_state);
    }

    #[test]
    fn from_sav_game_keeps_native_tick_and_both_date_timers_independent() {
        let mut sav = empty_sav(358, Map::new_flat(4, 4, 0));
        sav.game_time = Some(date::SavGameTime {
            // 14 Jun 2004 in OpenTTD's absolute Gregorian coordinate.
            calendar_date: 732_111,
            calendar_date_fract: 37,
            calendar_sub_date_fract: 44,
            // Economy may legitimately be one day behind the calendar.
            economy_date: 732_110,
            economy_date_fract: 12,
            days_since_last_month: 29,
            // Deliberately unrelated to `calendar_date * DAY_TICKS`.
            tick: 1_472_993,
            cur_tileloop_tile: 0x89AB_CDEF,
            trees_tick_counter: 73,
        });
        sav.random_state = Some([0x1020_3040, 0x5060_7080]);

        let state = GameState::from_sav_game(sav);
        assert_eq!(state.tick.get(), 1_472_993);
        assert_eq!(state.calendar.date, 19_888);
        assert_eq!(state.calendar.date_fract, 37);
        assert_eq!(state.calendar.sub_date_fract, 44);
        assert_eq!((state.calendar.year, state.calendar.month), (2004, 5));
        assert_eq!(state.economy_timer.date, 19_887);
        assert_eq!(state.economy_timer.date_fract, 12);
        assert_eq!(state.economy_timer.days_since_last_month, 29);
        assert_eq!(
            (state.economy_timer.year, state.economy_timer.month),
            (2004, 5)
        );
        assert_eq!(state.random.state, [0x1020_3040, 0x5060_7080]);
        assert_eq!(state.cur_tileloop_tile, 0x89AB_CDEF);
        assert_eq!(state.trees_tick_counter, 73);
    }

    #[test]
    fn from_sav_game_rehydrates_wallclock_economy_date_from_its_own_epoch() {
        let mut sav = empty_sav(358, Map::new_flat(4, 4, 0));
        sav.using_wallclock_units = true;
        sav.game_time = Some(date::SavGameTime {
            calendar_date: 732_111,
            calendar_date_fract: 0,
            calendar_sub_date_fract: 0,
            // 1 Feb 1960 in the 360-day wallclock economy calendar.
            economy_date: crate::timer::OPENTTD_WALLCLOCK_ECONOMY_BASE_DATE + 3_630,
            economy_date_fract: 21,
            days_since_last_month: 7,
            tick: 17,
            cur_tileloop_tile: 0,
            trees_tick_counter: 0,
        });

        let state = GameState::from_sav_game(sav);
        assert!(state.economy_timer.using_wallclock_units());
        assert_eq!(state.economy_timer.date, 3_630);
        assert_eq!(
            state.cur_tileloop_tile,
            crate::map::tile_loop::default_cur_tileloop_tile()
        );
        assert_eq!(state.economy_timer.date_fract, 21);
        assert_eq!(
            (state.economy_timer.year, state.economy_timer.month),
            (1960, 1)
        );
        assert_eq!(state.economy_timer.days_since_last_month, 7);
    }

    #[test]
    fn opaque_chunks_capture_future_fourcc_without_shadowing_rebuilt_tables() {
        let chunks = vec![
            chunks::RawChunk {
                name: *b"MAPT",
                ch_type: chunks::CH_RIFF,
                body: vec![1],
            },
            chunks::RawChunk {
                name: *b"VIEW",
                ch_type: chunks::CH_RIFF,
                body: vec![2, 3],
            },
            chunks::RawChunk {
                name: *b"CAPA",
                ch_type: chunks::CH_TABLE,
                body: vec![4],
            },
            chunks::RawChunk {
                name: *b"ZZZZ",
                ch_type: chunks::CH_RIFF,
                body: vec![5, 6],
            },
            chunks::RawChunk {
                name: *b"ORDR",
                ch_type: chunks::CH_ARRAY,
                body: vec![7],
            },
        ];

        let opaque = opaque_chunks_from_chunks(&chunks);
        assert_eq!(
            opaque,
            vec![
                SavOpaqueChunk {
                    name: *b"VIEW",
                    ch_type: chunks::CH_RIFF,
                    body: vec![2, 3],
                },
                SavOpaqueChunk {
                    name: *b"CAPA",
                    ch_type: chunks::CH_TABLE,
                    body: vec![4],
                },
                SavOpaqueChunk {
                    name: *b"ZZZZ",
                    ch_type: chunks::CH_RIFF,
                    body: vec![5, 6],
                },
            ]
        );
    }

    #[test]
    fn stop_kind_mapping() {
        assert_eq!(stop_kind_from_facilities(0x01), StopKind::RailStation);
        assert_eq!(stop_kind_from_facilities(0x05), StopKind::RailStation);
        assert_eq!(stop_kind_from_facilities(0x04), StopKind::BusStop);
        assert_eq!(stop_kind_from_facilities(0x02), StopKind::TruckStop);
        assert_eq!(stop_kind_from_facilities(0x08), StopKind::Airport);
        assert_eq!(stop_kind_from_facilities(0x10), StopKind::Dock);
    }

    #[test]
    fn from_sav_game_preserves_signal_side_settings() {
        let mut sav = empty_sav(352, Map::new_flat(4, 4, 0));
        sav.construction.road_vehicle_driving_side = crate::RoadVehicleDrivingSide::Right;
        sav.construction.train_signal_side = crate::TrainSignalSide::RoadVehicleDrivingSide;
        sav.snow_line_height = 2;

        let state = GameState::from_sav_game(sav);
        assert!(state.construction.signals_on_right());
        assert_eq!(state.snow_line_height, 2);
    }

    #[test]
    fn legacy_sav_uses_default_freight_train_weight_multiplier() {
        let mut sav = empty_sav(SLV_FREIGHT_TRAINS - 1, Map::new_flat(4, 4, 0));
        sav.freight_trains = 9;

        let state = GameState::from_sav_game(sav);

        assert_eq!(state.freight_trains, 1);
    }

    #[test]
    fn modern_sav_clamps_freight_train_weight_multiplier() {
        let mut sav = empty_sav(SLV_FREIGHT_TRAINS, Map::new_flat(4, 4, 0));
        sav.freight_trains = 0;

        let state = GameState::from_sav_game(sav);

        assert_eq!(state.freight_trains, 1);
    }

    #[test]
    fn legacy_sav_afterload_replants_vanilla_farm_fields() {
        let origin = TileCoord::new(32, 32);
        let orphan_field = TileCoord::new(1, 1);
        let mut map = Map::new_flat(64, 64, 0);
        let mut industry_tile = map.get(origin).expect("industry tile");
        industry_tile.kind = TileKind::Industry;
        industry_tile.mapt = 0x80;
        industry_tile.m5 = 33;
        industry_tile.m2 = 7;
        map.set_tile(origin, industry_tile).expect("set industry");
        let mut field = map.get(orphan_field).expect("legacy field");
        field.mapt = 0x02;
        field.m5 = crate::world_gen::clear_ground_m5(crate::world_gen::CLEAR_GROUND_FIELDS, 3);
        field.m1 = 7;
        field.m2 = 7;
        field.m3 = 4;
        map.set_tile(orphan_field, field).expect("set legacy field");

        let mut sav = empty_sav(31, map);
        sav.random_state = Some([0x1234_5678, 0x9ABC_DEF0]);
        sav.industries.push(SavIndustry {
            industry_id: 7,
            pos: origin,
            width: 1,
            height: 1,
            town_id: None,
            neutral_station_id: None,
            industry_type: 9,
            random_colour: 0,
            counter: 0,
            selected_layout: 0,
            random: 0,
            last_prod_year: 0,
            was_cargo_delivered: false,
            control_flags: 0,
            exclusive_supplier: None,
            founder: None,
            construction_date: 0,
            construction_type: crate::industry::INDUSTRY_CONSTRUCTION_UNKNOWN,
            prod_level: crate::industry::PRODLEVEL_DEFAULT,
            valid_history: 0,
            persistent_storage_id: None,
            produced: Vec::new(),
            accepted: Vec::new(),
        });

        let state = GameState::from_sav_game(sav);
        let cleared = state.map.get(orphan_field).expect("cleared field");
        assert_eq!(cleared.kind, TileKind::Grass);
        assert_eq!(cleared.mapt, 0x02);
        assert_eq!(
            crate::map::tree_tile_loop::clear_ground_type(cleared.m5),
            crate::world_gen::CLEAR_GROUND_GRASS
        );
        assert_eq!(cleared.m1, crate::company::OWNER_NONE_M1);
        assert_eq!(cleared.m2, 0);
        assert!(state.map.tiles().iter().any(|tile| {
            tile.kind == TileKind::Grass
                && crate::map::tree_tile_loop::clear_ground_type(tile.m5)
                    == crate::world_gen::CLEAR_GROUND_FIELDS
                && (u16::from(tile.m2) | (u16::from(tile.m2_hi) << 8)) == 7
        }));
        assert!(state.runtime.legacy_sav_afterload.is_none());
        assert!(state.runtime.industry_tile_dirty.contains(&orphan_field));
    }

    #[test]
    fn modern_sav_keeps_persisted_farm_fields() {
        let field_coord = TileCoord::new(4, 4);
        let mut map = Map::new_flat(8, 8, 0);
        let mut field = map.get(field_coord).expect("field");
        field.m5 = crate::world_gen::clear_ground_m5(crate::world_gen::CLEAR_GROUND_FIELDS, 3);
        field.m2 = 9;
        field.m3 = 6;
        map.set_tile(field_coord, field).expect("set field");
        let sav = empty_sav(32, map);

        let state = GameState::from_sav_game(sav);
        let loaded = state.map.get(field_coord).expect("loaded field");
        assert_eq!(
            crate::map::tree_tile_loop::clear_ground_type(loaded.m5),
            crate::world_gen::CLEAR_GROUND_FIELDS
        );
        assert_eq!(loaded.m2, 9);
        assert_eq!(loaded.m3, 6);
        assert!(state.runtime.legacy_sav_afterload.is_none());
    }

    #[test]
    fn sav_industry_catalog_rehydrates_persisted_dynamic_cargo_slots() {
        use crate::industry_spec::{
            INDUSTRY_CALLBACK_INPUT_CARGO_TYPES_MASK, INDUSTRY_CALLBACK_OUTPUT_CARGO_TYPES_MASK,
            IndustrySpecDef,
        };

        let pos = TileCoord::new(3, 3);
        let mut state = GameState::new(8, 8);
        state
            .industries
            .push(crate::Industry::new(pos, crate::IndustryKind::Factory).with_instance_id(7));
        state.industry_overrides[0] = 37;
        state.industry_spec_catalog.push(IndustrySpecDef {
            id: 37,
            local_id: 0,
            subst_id: 0,
            override_id: Some(0),
            layouts: Vec::new(),
            produced_cargo_indices: vec![1, 7],
            produced_cargo_labels: vec!["COAL".into(), "WOOD".into()],
            accepted_cargo_indices: vec![1],
            accepted_cargo_labels: vec!["COAL".into()],
            production_rates: vec![8, 12],
            input_multipliers: vec![64, 128],
            callback_mask: INDUSTRY_CALLBACK_INPUT_CARGO_TYPES_MASK
                | INDUSTRY_CALLBACK_OUTPUT_CARGO_TYPES_MASK,
            behaviour: 0,
            cost_multiplier: 1,
            associated_badges: Vec::new(),
            newgrf_badge_translation: Vec::new(),
            name: "Saved dynamic industry".into(),
            from_newgrf: true,
            grfid: 0x5341_5601,
            newgrf_local_id: 0,
            newgrf_runtime: None,
        });
        state.sav_industry_histories.push(SavIndustry {
            industry_id: 7,
            pos,
            width: 1,
            height: 1,
            town_id: None,
            neutral_station_id: None,
            industry_type: 0,
            random_colour: 0,
            counter: 0,
            selected_layout: 0,
            random: 0x1234,
            last_prod_year: 0,
            was_cargo_delivered: false,
            control_flags: 0,
            exclusive_supplier: None,
            founder: None,
            construction_date: 0,
            construction_type: crate::industry::INDUSTRY_CONSTRUCTION_UNKNOWN,
            prod_level: crate::industry::PRODLEVEL_DEFAULT,
            valid_history: 0,
            persistent_storage_id: None,
            produced: vec![
                SavIndustryProducedCargo {
                    cargo_slot: 0xFF,
                    waiting: 3,
                    rate: 0,
                    history: Vec::new(),
                },
                SavIndustryProducedCargo {
                    cargo_slot: 1,
                    waiting: 23,
                    rate: 7,
                    history: Vec::new(),
                },
            ],
            accepted: vec![SavIndustryAcceptedCargo {
                cargo_slot: 1,
                waiting: 11,
                last_accepted: 19,
                accumulated_waiting: 0,
                history: Vec::new(),
            }],
        });

        assert_eq!(
            crate::sav::rehydrate_sav_industries_with_catalog(&mut state),
            1
        );
        let industry = &state.industries[0];
        assert_eq!(industry.newgrf_type_id, Some(37));
        assert!(industry.newgrf_dynamic_cargo_types);
        assert_eq!(
            industry.newgrf_output_cargo_slots,
            vec![None, Some(crate::CargoType::Coal)]
        );
        assert_eq!(industry.newgrf_output_cargo, Some(crate::CargoType::Coal));
        assert_eq!(industry.stock, 23);
        assert_eq!(
            industry
                .newgrf_accepted_cargo_waiting
                .get(crate::CargoType::Coal),
            11
        );
        assert_eq!(industry.newgrf_processing_inputs[0].multiplier, 64);
        assert_eq!(industry.newgrf_production_rate, Some(7));
    }

    #[test]
    fn airport_fallback_does_not_retag_oilrig_station_tiles() {
        let oilrig = TileCoord::new(3, 3);
        let mut sav = empty_sav(352, Map::new_flat(8, 8, 0));
        sav.map
            .set_tile(
                oilrig,
                crate::Tile {
                    height: 0,
                    kind: TileKind::Station,
                    mapt: 0x50,
                    m5: 0,
                    m1: 0,
                    m6: crate::station::STATION_TYPE_OILRIG << 3,
                    m8: 0,
                    m3: 0,
                    m2: 0,
                    m2_hi: 0,
                    m7: 0,
                    m3hi: 0,
                },
            )
            .expect("oilrig tile");
        sav.stations.push(SavStation {
            station_id: 7,
            pos: oilrig,
            airport_origin: None,
            owner: crate::company::CompanyId::NONE.0,
            name: Some("Plataforma".to_string()),
            facilities: FACIL_AIRPORT | FACIL_DOCK,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 9,
            airport_w: 1,
            airport_h: 1,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0,
            last_vehicle_type: 0xFF,
            time_since_load: u8::MAX,
            time_since_unload: u8::MAX,
            airport_persistent_storage_id: None,
            cargo: Vec::new(),
        });

        let state = GameState::from_sav_game(sav);
        let station = state.stations.first().expect("station");
        assert!(station.owner.is_neutral());
        assert_eq!(station.stop_kind, StopKind::OilRig);
        assert_eq!(station.airport_tiles, vec![oilrig]);
        assert_eq!(state.map.get_kind(oilrig), Some(TileKind::Station));
        assert_eq!(
            state.map.get(oilrig).map(|tile| tile.m6),
            Some(crate::station::STATION_TYPE_OILRIG << 3)
        );
    }

    #[test]
    fn from_sav_game_reconstructs_imported_dock_footprint_by_station_id() {
        let first_land = TileCoord::new(2, 3);
        let first_water = crate::station::dock_water_tile(first_land, 1);
        let second_land = TileCoord::new(6, 3);
        let second_water = crate::station::dock_water_tile(second_land, 1);
        let station_id = 0x1234_u16;
        let mut map = Map::new_flat(10, 8, 0);
        for (land, water) in [(first_land, first_water), (second_land, second_water)] {
            let mut land_tile = map.get(land).expect("dock land");
            land_tile.kind = TileKind::Station;
            land_tile.m5 = 1;
            land_tile.m6 = crate::station::STATION_TYPE_DOCK << 3;
            map.set_tile(land, land_tile).expect("set dock land");
            map.set_m2_u16(land, station_id).expect("dock land id");

            let mut water_tile = map.get(water).expect("dock water");
            water_tile.kind = TileKind::Station;
            water_tile.m5 = crate::station::DOCK_WATER_PART_GFX;
            water_tile.m6 = crate::station::STATION_TYPE_DOCK << 3;
            map.set_tile(water, water_tile).expect("set dock water");
            map.set_m2_u16(water, station_id).expect("dock water id");
        }

        let mut sav = empty_sav(352, map);
        sav.stations.push(SavStation {
            station_id: u32::from(station_id),
            pos: first_land,
            airport_origin: None,
            owner: crate::company::CompanyId::PLAYER.0,
            name: Some("Muelle importado".into()),
            facilities: FACIL_DOCK,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 0,
            airport_w: 0,
            airport_h: 0,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0,
            last_vehicle_type: 0xFF,
            time_since_load: u8::MAX,
            time_since_unload: u8::MAX,
            airport_persistent_storage_id: None,
            cargo: Vec::new(),
        });

        let state = GameState::from_sav_game(sav);
        let station = state.stations.first().expect("dock station");
        assert_eq!(station.stop_kind, StopKind::Dock);
        assert!(station.joined_tiles.contains(&first_water));
        assert!(station.joined_tiles.contains(&second_land));
        assert!(station.joined_tiles.contains(&second_water));
        assert!(station.covers_tile(first_water));
        assert!(station.covers_tile(second_water));
        assert_eq!(state.map.get(first_land).map(|tile| tile.m2), Some(0x34));
        assert_eq!(state.map.get(first_land).map(|tile| tile.m2_hi), Some(0x12));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn from_sav_game_preserves_docks_and_road_stops_on_intermodal_station() {
        let anchor = TileCoord::new(1, 1);
        let first_land = TileCoord::new(2, 3);
        let first_water = crate::station::dock_water_tile(first_land, 1);
        let second_land = TileCoord::new(6, 3);
        let second_water = crate::station::dock_water_tile(second_land, 1);
        let station_id = 0x2345_u16;
        let mut map = Map::new_flat(10, 8, 0);

        let mut rail_tile = map.get(anchor).expect("intermodal rail anchor");
        rail_tile.kind = TileKind::Station;
        rail_tile.m6 = 0;
        map.set_tile(anchor, rail_tile).expect("set rail anchor");
        map.set_m2_u16(anchor, station_id)
            .expect("rail anchor station id");

        for (land, water) in [(first_land, first_water), (second_land, second_water)] {
            let mut land_tile = map.get(land).expect("dock land");
            land_tile.kind = TileKind::Station;
            land_tile.m5 = 1;
            land_tile.m6 = crate::station::STATION_TYPE_DOCK << 3;
            map.set_tile(land, land_tile).expect("set dock land");
            map.set_m2_u16(land, station_id).expect("dock land id");

            let mut water_tile = map.get(water).expect("dock water");
            water_tile.kind = TileKind::Station;
            water_tile.m5 = crate::station::DOCK_WATER_PART_GFX;
            water_tile.m6 = crate::station::STATION_TYPE_DOCK << 3;
            map.set_tile(water, water_tile).expect("set dock water");
            map.set_m2_u16(water, station_id).expect("dock water id");
        }

        let truck_stop = TileCoord::new(8, 6);
        let bus_stop = TileCoord::new(8, 3);
        let foreign_stop = TileCoord::new(8, 5);
        for (pos, kind, id) in [
            (truck_stop, 2, station_id),
            (bus_stop, 3, station_id),
            (foreign_stop, 2, station_id + 1),
        ] {
            let mut tile = map.get(pos).expect("road stop tile");
            tile.kind = TileKind::Station;
            tile.mapt = 0x50;
            tile.m6 = kind << 3;
            map.set_tile(pos, tile).expect("road stop bytes");
            map.set_m2_u16(pos, id).expect("road stop station id");
        }
        let mut sav = empty_sav(352, map);
        sav.stations.push(SavStation {
            station_id: u32::from(station_id),
            pos: anchor,
            airport_origin: None,
            owner: crate::company::CompanyId::PLAYER.0,
            name: Some("Intermodal con muelles".into()),
            facilities: FACIL_TRAIN | FACIL_DOCK | FACIL_TRUCK_STOP | FACIL_BUS_STOP,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 0,
            airport_w: 0,
            airport_h: 0,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0,
            last_vehicle_type: 0xFF,
            time_since_load: u8::MAX,
            time_since_unload: u8::MAX,
            airport_persistent_storage_id: None,
            cargo: Vec::new(),
        });

        let state = GameState::from_sav_game(sav);
        let station = state.stations.first().expect("intermodal station");
        assert_eq!(station.stop_kind, StopKind::RailStation);
        assert_eq!(
            station.effective_facilities(),
            FACIL_TRAIN | FACIL_DOCK | FACIL_TRUCK_STOP | FACIL_BUS_STOP
        );
        assert!(station.can_service_vehicle(crate::vehicle::VehicleKind::Train));
        assert!(station.can_service_vehicle(crate::vehicle::VehicleKind::Ship));
        for tile in [first_land, first_water, second_land, second_water] {
            assert!(station.covers_tile(tile), "missing dock tile {tile:?}");
        }
        assert!(station.covers_tile(truck_stop));
        assert!(station.covers_tile(bus_stop));
        assert!(!station.covers_tile(foreign_stop));
        assert_eq!(
            crate::station::road_stop_tiles_for_station(
                &state.map,
                &state.stations,
                crate::VehicleKind::Truck,
                anchor,
                anchor
            ),
            vec![truck_stop]
        );
        assert_eq!(
            crate::station::road_stop_tiles_for_station(
                &state.map,
                &state.stations,
                crate::VehicleKind::Bus,
                anchor,
                anchor
            ),
            vec![bus_stop]
        );
        let dock_tiles = crate::station::dock_station_tiles(&state.map, station);
        assert_eq!(dock_tiles.len(), 4);
        assert!(dock_tiles.contains(&first_land));
        assert!(dock_tiles.contains(&first_water));
        assert!(dock_tiles.contains(&second_land));
        assert!(dock_tiles.contains(&second_water));
    }

    #[test]
    fn from_sav_game_restores_station_owner_and_industry_exclusivity_links() {
        let industry_pos = TileCoord::new(4, 4);
        let station_pos = TileCoord::new(4, 5);
        let mut map = Map::new_flat(8, 8, 0);
        let mut industry_tile = map.get(industry_pos).expect("industry tile");
        industry_tile.kind = TileKind::Industry;
        industry_tile.m2 = 4;
        map.set_tile(industry_pos, industry_tile)
            .expect("set industry");
        let mut station_tile = map.get(station_pos).expect("station tile");
        station_tile.kind = TileKind::Station;
        station_tile.m2 = 7;
        station_tile.m6 = crate::station::STATION_TYPE_DOCK << 3;
        map.set_tile(station_pos, station_tile)
            .expect("set station");

        let mut sav = empty_sav(352, map);
        sav.stations.push(SavStation {
            station_id: 7,
            pos: station_pos,
            airport_origin: None,
            owner: crate::company::CompanyId::NONE.0,
            name: Some("Neutral Dock".into()),
            facilities: FACIL_DOCK,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 0,
            airport_w: 0,
            airport_h: 0,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0,
            last_vehicle_type: 0xFF,
            time_since_load: u8::MAX,
            time_since_unload: u8::MAX,
            airport_persistent_storage_id: None,
            cargo: Vec::new(),
        });
        sav.industries.push(SavIndustry {
            industry_id: 4,
            pos: industry_pos,
            width: 1,
            height: 1,
            town_id: None,
            neutral_station_id: Some(7),
            industry_type: 7,
            random_colour: 0,
            counter: 0,
            selected_layout: 0,
            random: 0,
            last_prod_year: 0,
            was_cargo_delivered: false,
            control_flags: 0,
            exclusive_supplier: Some(2),
            founder: None,
            construction_date: 0,
            construction_type: crate::industry::INDUSTRY_CONSTRUCTION_UNKNOWN,
            prod_level: crate::industry::PRODLEVEL_DEFAULT,
            valid_history: 0,
            persistent_storage_id: None,
            produced: Vec::new(),
            accepted: Vec::new(),
        });

        let state = GameState::from_sav_game(sav);
        assert_eq!(state.stations[0].owner, crate::company::CompanyId::NONE);
        assert_eq!(state.stations[0].neutral_industry_id, Some(4));
        assert_eq!(
            state.industries[0].exclusive_supplier,
            Some(crate::company::CompanyId(2))
        );
        assert_eq!(state.industries[0].neutral_station_id, Some(7));
    }

    #[test]
    fn from_sav_game_preserves_native_road_stop_tile_mapping() {
        let tile_pos = TileCoord::new(2, 2);
        let mut sav = empty_sav(352, Map::new_flat(8, 8, 0));
        let mut tile = sav.map.get(tile_pos).expect("tile");
        tile.kind = TileKind::Station;
        tile.m2 = 7;
        tile.m8 = 1; // roadstopspeclist[1]
        tile.m6 = 3 << 3; // bus stop
        sav.map.set_tile(tile_pos, tile).expect("road stop tile");
        sav.stations.push(SavStation {
            station_id: 7,
            pos: tile_pos,
            airport_origin: None,
            owner: crate::company::CompanyId::PLAYER.0,
            name: Some("Parada importada".into()),
            facilities: FACIL_BUS_STOP,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 0,
            airport_w: 0,
            airport_h: 0,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0x0E,
            last_vehicle_type: 2,
            time_since_load: 17,
            time_since_unload: 19,
            airport_persistent_storage_id: None,
            cargo: Vec::new(),
        });
        sav.road_stop_station_data.insert(
            7,
            SavRoadStopStationData {
                specs: vec![
                    SavRoadStopSpecMapping {
                        grfid: 0,
                        localidx: 0,
                    },
                    SavRoadStopSpecMapping {
                        grfid: 0x4455_6677,
                        localidx: 0x1234,
                    },
                ],
                tiles: vec![SavRoadStopTileData {
                    tile: tile_pos,
                    random_bits: 0xA5,
                    animation_frame: 6,
                }],
            },
        );

        let state = GameState::from_sav_game(sav);
        assert_eq!(state.stations[0].had_vehicle_of_type, 0x0E);
        assert_eq!(state.stations[0].last_vehicle_type, Some(VehicleKind::Ship));
        assert_eq!(state.stations[0].time_since_load, 17);
        assert_eq!(state.stations[0].time_since_unload, 19);
        let tile_state = state.stations[0]
            .road_stop_tile_state(tile_pos)
            .expect("estado custom por tesela");
        assert_eq!(tile_state.spec, None);
        assert_eq!(tile_state.saved_grfid, Some(0x4455_6677));
        assert_eq!(tile_state.saved_local_id, Some(0x1234));
        assert_eq!(tile_state.random_bits, 0xA5);
        assert_eq!(tile_state.animation_frame, 6);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn from_sav_game_imports_station_capa_packets_in_core() {
        let source = TileCoord::new(1, 1);
        let destination = TileCoord::new(5, 5);
        let mut sav = empty_sav(352, Map::new_flat(8, 8, 0));
        sav.stations = vec![
            SavStation {
                station_id: 0,
                pos: source,
                airport_origin: None,
                owner: crate::company::CompanyId::PLAYER.0,
                name: Some("Origen".to_string()),
                facilities: FACIL_TRAIN,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                had_vehicle_of_type: 0,
                last_vehicle_type: 0xFF,
                time_since_load: u8::MAX,
                time_since_unload: u8::MAX,
                airport_persistent_storage_id: None,
                cargo: vec![entities::SavStationCargo {
                    cargo_slot: 1,
                    packet_ids: vec![42],
                    reserved: 2,
                }],
            },
            SavStation {
                station_id: 1,
                pos: destination,
                airport_origin: None,
                owner: crate::company::CompanyId::PLAYER.0,
                name: Some("Destino".to_string()),
                facilities: FACIL_TRAIN,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                had_vehicle_of_type: 0,
                last_vehicle_type: 0xFF,
                time_since_load: u8::MAX,
                time_since_unload: u8::MAX,
                airport_persistent_storage_id: None,
                cargo: Vec::new(),
            },
        ];
        sav.cargo_packets = vec![entities::SavCargoPacket {
            packet_id: 42,
            source_station_id: Some(0),
            source_xy: Some(TileCoord::new(2, 2)),
            next_hop_station_id: Some(1),
            count: 9,
            periods_in_transit: 7,
            feeder_share: 11,
            source_type: 0,
            source_id: None,
            travelled_x: 0,
            travelled_y: 0,
        }];
        for (station_id, pos) in [(0, source), (1, destination)] {
            sav.station_index.insert(
                station_id,
                entities::SavStationIndex {
                    pos,
                    owner: crate::company::CompanyId::PLAYER.0,
                    is_waypoint: false,
                    facilities: FACIL_TRAIN,
                    name: None,
                    string_id: None,
                    build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                    town_id: None,
                    airport_type: 0,
                    airport_w: 0,
                    airport_h: 0,
                    airport_layout: 0,
                    airport_rotation: 0,
                    airport_blocks: 0,
                    airport_persistent_storage_id: None,
                },
            );
        }

        let state = GameState::from_sav_game(sav);
        let station = &state.stations[0];
        assert_eq!(station.cargo_stock.coal, 9);
        assert_eq!(station.cargo_packets.reserved, 2);
        assert_eq!(
            station
                .cargo_packets
                .reserved_by_cargo
                .get(&crate::CargoType::Coal),
            Some(&2)
        );
        let packet = station
            .cargo_packets
            .packets()
            .next()
            .expect("imported packet");
        assert_eq!(packet.source, TileCoord::new(2, 2));
        assert_eq!(packet.first_station, Some(source));
        assert_eq!(packet.next_hop, Some(destination));
        assert_eq!(packet.periods_in_transit, 7);
        assert_eq!(packet.feeder_share, 11);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn from_sav_game_resolves_modern_station_cargo_as_global_ids() {
        let station_pos = TileCoord::new(2, 2);
        let mut sav = empty_sav(352, Map::new_flat(8, 8, 0));
        sav.climate = crate::Climate::SubArctic;
        sav.stations.push(SavStation {
            station_id: 0,
            pos: station_pos,
            airport_origin: None,
            owner: crate::company::CompanyId::PLAYER.0,
            name: Some("Global".to_string()),
            facilities: FACIL_TRAIN,
            string_id: None,
            build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
            town_id: None,
            airport_type: 0,
            airport_w: 0,
            airport_h: 0,
            airport_layout: 0,
            airport_rotation: 0,
            airport_blocks: 0,
            had_vehicle_of_type: 0,
            last_vehicle_type: 0xFF,
            time_since_load: u8::MAX,
            time_since_unload: u8::MAX,
            airport_persistent_storage_id: None,
            cargo: vec![
                entities::SavStationCargo {
                    // Modern slot 6 is global GRAI, not arctic WHEA.
                    cargo_slot: 6,
                    packet_ids: vec![1],
                    reserved: 0,
                },
                entities::SavStationCargo {
                    cargo_slot: 11,
                    packet_ids: vec![2],
                    reserved: 0,
                },
                entities::SavStationCargo {
                    cargo_slot: 42,
                    packet_ids: vec![3],
                    reserved: 0,
                },
                entities::SavStationCargo {
                    // Modern slot 63 is the final executable CargoSpec slot.
                    cargo_slot: 63,
                    packet_ids: vec![4],
                    reserved: 0,
                },
            ],
        });
        sav.cargo_packets = vec![
            entities::SavCargoPacket {
                packet_id: 1,
                source_station_id: None,
                source_xy: Some(station_pos),
                next_hop_station_id: None,
                count: 4,
                periods_in_transit: 0,
                feeder_share: 0,
                source_type: 0,
                source_id: None,
                travelled_x: 0,
                travelled_y: 0,
            },
            entities::SavCargoPacket {
                packet_id: 2,
                source_station_id: None,
                source_xy: Some(station_pos),
                next_hop_station_id: None,
                count: 7,
                periods_in_transit: 0,
                feeder_share: 0,
                source_type: 0,
                source_id: None,
                travelled_x: 0,
                travelled_y: 0,
            },
            entities::SavCargoPacket {
                packet_id: 3,
                source_station_id: None,
                source_xy: Some(station_pos),
                next_hop_station_id: None,
                count: 9,
                periods_in_transit: 0,
                feeder_share: 0,
                source_type: 0,
                source_id: None,
                travelled_x: 0,
                travelled_y: 0,
            },
            entities::SavCargoPacket {
                packet_id: 4,
                source_station_id: None,
                source_xy: Some(station_pos),
                next_hop_station_id: None,
                count: 13,
                periods_in_transit: 0,
                feeder_share: 0,
                source_type: 0,
                source_id: None,
                travelled_x: 0,
                travelled_y: 0,
            },
        ];

        let state = GameState::from_sav_game(sav);
        let station = &state.stations[0];
        assert_eq!(station.cargo_stock.grain, 4);
        assert_eq!(station.cargo_stock.wheat, 7);
        assert_eq!(station.cargo_stock.custom[11], 9);
        assert_eq!(station.cargo_stock.custom[32], 13);
    }

    #[test]
    fn modern_sav_keeps_rail_depot_pbs_reservation() {
        let pos = TileCoord::new(7, 9);
        let mut map = Map::new_flat(64, 64, 0);
        let mut depot = map.get(pos).expect("rail depot tile");
        depot.kind = TileKind::RailDepot;
        depot.mapt = 0x10;
        depot.m5 = 0xD2;
        map.set_tile(pos, depot).expect("set rail depot tile");

        let state = GameState::from_sav_game(empty_sav(SLV_DEPOT_RESERVATION_PERSISTED, map));
        assert_eq!(state.map.get(pos).map(|tile| tile.m5), Some(0xD2));
        assert!(crate::depot::has_depot_reservation(&state.map, pos));
    }

    #[test]
    fn legacy_sav_rebuilds_rail_depot_pbs_reservation() {
        let pos = TileCoord::new(7, 9);
        let mut map = Map::new_flat(64, 64, 0);
        let mut depot = map.get(pos).expect("rail depot tile");
        depot.kind = TileKind::RailDepot;
        depot.mapt = 0x10;
        depot.m5 = 0xD2;
        map.set_tile(pos, depot).expect("set rail depot tile");

        let state = GameState::from_sav_game(empty_sav(SLV_DEPOT_RESERVATION_PERSISTED - 1, map));
        assert_eq!(state.map.get(pos).map(|tile| tile.m5), Some(0xC2));
        assert!(!crate::depot::has_depot_reservation(&state.map, pos));
    }

    #[test]
    fn rail_pixel_uses_axis_of_openttd_direction() {
        use crate::vehicle::{DIR_NE, DIR_NW, DIR_SE};
        // Fixture PBS: DIR_NE, x_fract=10 → 15-10=5.
        assert_eq!(rail_pixel_from_openttd_pos(762, 600, DIR_NE), 5);
        // Dual norte: DIR_NW, y_fract=14 → 15-14=1.
        assert_eq!(rail_pixel_from_openttd_pos(424, 126, DIR_NW), 1);
        // Dual sur: DIR_SE, y_fract=3 → 3.
        assert_eq!(rail_pixel_from_openttd_pos(408, 227, DIR_SE), 3);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn from_sav_game_builds_state_with_entities() {
        let mut map = Map::new_flat(64, 64, 0);
        // Dos vías colineales separadas por bosque no forman un puente. El
        // importador debe preservar el hueco tal cual venía en el save.
        let forest_gap = crate::TileCoord::new(2, 1);
        for c in [crate::TileCoord::new(1, 1), crate::TileCoord::new(3, 1)] {
            let mut tile = map.get(c).expect("rail endpoint");
            tile.kind = TileKind::Rail;
            tile.mapt = 0x10;
            tile.m5 = crate::map::RAIL_TB_X;
            map.set_tile(c, tile).expect("set rail endpoint");
        }
        let mut forest = map.get(forest_gap).expect("forest gap");
        forest.kind = TileKind::Forest;
        forest.mapt = 0x40;
        map.set_tile(forest_gap, forest).expect("set forest gap");
        // Estación integrada: tren + buses + aeropuerto. El tile de avión no
        // coincide con el ancla de la estación y conserva el `StationGfx`
        // vanilla en `m5`.
        let airport_tile = crate::TileCoord::new(12, 12);
        let mut airport = map.get(airport_tile).expect("airport tile");
        airport.kind = TileKind::Station;
        airport.mapt = 0x50;
        airport.m2 = 1;
        airport.m6 = 1 << 3;
        airport.m5 = 14;
        map.set_tile(airport_tile, airport)
            .expect("set airport tile");
        let sav = SavGame {
            version: 300,
            map,
            extras: OttdmapExtras::default(),
            stations: vec![
                SavStation {
                    station_id: 0,
                    pos: crate::TileCoord::new(3, 3),
                    airport_origin: None,
                    owner: crate::company::CompanyId::PLAYER.0,
                    name: Some("Estación Norte".into()),
                    facilities: 0x01,
                    string_id: None,
                    build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                    town_id: None,
                    airport_type: 0,
                    airport_w: 0,
                    airport_h: 0,
                    airport_layout: 0,
                    airport_rotation: 0,
                    airport_blocks: 0,
                    had_vehicle_of_type: 0,
                    last_vehicle_type: 0xFF,
                    time_since_load: u8::MAX,
                    time_since_unload: u8::MAX,
                    airport_persistent_storage_id: None,
                    cargo: Vec::new(),
                },
                SavStation {
                    station_id: 1,
                    pos: crate::TileCoord::new(10, 10),
                    airport_origin: None,
                    owner: crate::company::CompanyId(1).0,
                    name: Some("Intermodal".into()),
                    facilities: FACIL_TRAIN | FACIL_BUS_STOP | FACIL_AIRPORT,
                    string_id: None,
                    build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                    town_id: None,
                    airport_type: 10,
                    airport_w: 9,
                    airport_h: 11,
                    airport_layout: 3,
                    airport_rotation: 6,
                    airport_blocks: 0,
                    had_vehicle_of_type: 0,
                    last_vehicle_type: 0xFF,
                    time_since_load: u8::MAX,
                    time_since_unload: u8::MAX,
                    airport_persistent_storage_id: None,
                    cargo: Vec::new(),
                },
            ],
            signs: Vec::new(),
            rail_type_labels: Vec::new(),
            road_type_labels: Vec::new(),
            depots: Vec::new(),
            towns: vec![Town {
                id: 0,
                pos: crate::TileCoord::new(10, 10),
                name: "Springfield".into(),
                population: 500,
                passengers_served: 0,
                mail_served: 0,
                growth_funded: 0,
                ..Default::default()
            }],
            town_persistent_storage_ids: HashMap::new(),
            industries: Vec::new(),
            persistent_storages: Vec::new(),
            cargo_packets: Vec::new(),
            cargo_payments: Vec::new(),
            link_graph: LinkGraphStats::default(),
            linkgraph_jobs: Vec::new(),
            linkgraph_schedule: linkgraph::SavLinkGraphSchedule::default(),
            cargo_dist: crate::flow_stat::CargoDistSettings::default(),
            vehicles: vec![
                SavVehicle {
                    sav_id: 0,
                    owner: 0,
                    unit_number: 0,
                    // Las unidades pueden estar separadas por filas de otros
                    // tipos de vehículo en `VEHS`.
                    next_sav_id: Some(3),
                    next_shared_sav_id: None,
                    group_id: None,
                    timetable_start: 0,
                    current_order_time: 0,
                    timetable_lateness: 0,
                    depot_unbunching_last_departure: 0,
                    depot_unbunching_next_departure: 0,
                    round_trip_time: 0,
                    vehicle_flags: 0b1_1000,
                    random_bits: 0,
                    waiting_random_triggers: 0,
                    last_station_visited: None,
                    last_loading_station: None,
                    last_loading_tick: 0,
                    service_interval: 150,
                    reliability: 8_500,
                    reliability_spd_dec: crate::engine::DEFAULT_RELIABILITY_SPD_DEC,
                    breakdown_ctr: 0,
                    breakdown_delay: 0,
                    breakdowns_since_last_service: 0,
                    breakdown_chance: 0,
                    profit_this_year: 0,
                    profit_last_year: 0,
                    order_list_id: None,
                    kind: SavVehicleKind::Train,
                    name: None,
                    pos: crate::TileCoord::new(5, 5),
                    raw_tile: crate::TileCoord::new(5, 5),
                    dest: Some(crate::TileCoord::new(5, 5)),
                    progress: 0,
                    motion_counter: 0,
                    x_pos: 5 * 16,
                    y_pos: 5 * 16,
                    z_pos: 0,
                    cur_speed: 0,
                    subspeed: 0,
                    acceleration: 0,
                    sprite_num: 0,
                    road_state: 0,
                    road_frame: 0,
                    road_blocked_ctr: 0,
                    road_overtaking: 0,
                    road_overtaking_ctr: 0,
                    road_crashed_ctr: 0,
                    road_reverse_ctr: 0,
                    road_gv_flags: 0,
                    road_path: Vec::new(),
                    train_crash_anim_pos: 0,
                    train_force_proceed: 0,
                    train_track: 0,
                    train_flags: 0,
                    train_gv_flags: 0,
                    train_wait_counter: 0,
                    ship_state: 0,
                    ship_rotation: 0,
                    ship_flags: 0,
                    ship_path: Vec::new(),
                    ship_track: 0,
                    direction: 0,
                    engine_type: 0,
                    cargo_type: 9,
                    cargo_subtype: 0,
                    cargo: 0,
                    cargo_capacity: 0,
                    aircraft_mail_capacity: 0,
                    aircraft_mail_cargo: 0,
                    aircraft_mail_packet_ids: Vec::new(),
                    aircraft_mail_age_counter: 0,
                    refit_capacity: 0,
                    cargo_packet_ids: Vec::new(),
                    cargo_action_counts: [0; 4],
                    cargo_age_counter: 0,
                    age_days: 0,
                    economy_age_days: 0,
                    max_age_days: 0,
                    date_of_last_service: 0,
                    date_of_last_service_newgrf: 0,
                    build_year: 0,
                    load_unload_ticks: 0,
                    cargo_paid_for: 0,
                    value: 0,
                    orders: Vec::new(),
                    current_order: 0,
                    cur_implicit_order_index: 0,
                    current_order_state: crate::vehicle::VehicleOrderRuntime {
                        order_type: 0,
                        flags: 0,
                        dest: 0,
                        refit_cargo: 0xFF,
                        wait_time: 0,
                        travel_time: 0,
                        max_speed: u16::MAX,
                    },
                    day_counter: 0,
                    tick_counter: 0,
                    running_ticks: 0,
                    running: true,
                    is_wagon: false,
                    is_multiheaded: false,
                    is_rear_dualheaded: false,
                    is_helicopter: false,
                    airport_pos: 0,
                    airport_previous_pos: 0,
                    airport_state: 0,
                    airport_targetairport: 0,
                    aircraft_crashed_counter: 0,
                    aircraft_number_consecutive_turns: 0,
                    aircraft_turn_counter: 0,
                    aircraft_flags: 0,
                    aircraft_rotor_speed: 0,
                },
                SavVehicle {
                    sav_id: 1,
                    owner: 0,
                    unit_number: 0,
                    next_sav_id: None,
                    next_shared_sav_id: None,
                    group_id: None,
                    timetable_start: 0,
                    current_order_time: 0,
                    timetable_lateness: 0,
                    depot_unbunching_last_departure: 0,
                    depot_unbunching_next_departure: 0,
                    round_trip_time: 0,
                    vehicle_flags: 0,
                    random_bits: 0,
                    waiting_random_triggers: 0,
                    last_station_visited: None,
                    last_loading_station: None,
                    last_loading_tick: 0,
                    service_interval: 150,
                    reliability: 8_500,
                    reliability_spd_dec: crate::engine::DEFAULT_RELIABILITY_SPD_DEC,
                    breakdown_ctr: 0,
                    breakdown_delay: 0,
                    breakdowns_since_last_service: 0,
                    breakdown_chance: 0,
                    profit_this_year: 0,
                    profit_last_year: 0,
                    order_list_id: None,
                    kind: SavVehicleKind::RoadVehicle,
                    name: None,
                    pos: crate::TileCoord::new(6, 6),
                    raw_tile: crate::TileCoord::new(6, 6),
                    dest: Some(crate::TileCoord::new(6, 6)),
                    progress: 0,
                    motion_counter: 0,
                    x_pos: 6 * 16,
                    y_pos: 6 * 16,
                    z_pos: 0,
                    cur_speed: 0,
                    subspeed: 0,
                    acceleration: 0,
                    sprite_num: 0,
                    road_state: 0,
                    road_frame: 0,
                    road_blocked_ctr: 0,
                    road_overtaking: 0,
                    road_overtaking_ctr: 0,
                    road_crashed_ctr: 0,
                    road_reverse_ctr: 0,
                    road_gv_flags: 0,
                    road_path: Vec::new(),
                    train_crash_anim_pos: 0,
                    train_force_proceed: 0,
                    train_track: 0,
                    train_flags: 0,
                    train_gv_flags: 0,
                    train_wait_counter: 0,
                    ship_state: 0,
                    ship_rotation: 0,
                    ship_flags: 0,
                    ship_path: Vec::new(),
                    ship_track: 0,
                    direction: 0,
                    engine_type: 0,
                    cargo_type: 0,
                    cargo_subtype: 0,
                    cargo: 0,
                    cargo_capacity: 0,
                    aircraft_mail_capacity: 0,
                    aircraft_mail_cargo: 0,
                    aircraft_mail_packet_ids: Vec::new(),
                    aircraft_mail_age_counter: 0,
                    refit_capacity: 0,
                    cargo_packet_ids: Vec::new(),
                    cargo_action_counts: [0; 4],
                    cargo_age_counter: 0,
                    age_days: 0,
                    economy_age_days: 0,
                    max_age_days: 0,
                    date_of_last_service: 0,
                    date_of_last_service_newgrf: 0,
                    build_year: 0,
                    load_unload_ticks: 0,
                    cargo_paid_for: 0,
                    value: 0,
                    orders: Vec::new(),
                    current_order: 0,
                    cur_implicit_order_index: 0,
                    current_order_state: crate::vehicle::VehicleOrderRuntime {
                        order_type: 0,
                        flags: 0,
                        dest: 0,
                        refit_cargo: 0xFF,
                        wait_time: 0,
                        travel_time: 0,
                        max_speed: u16::MAX,
                    },
                    day_counter: 0,
                    tick_counter: 0,
                    running_ticks: 0,
                    running: true,
                    is_wagon: false,
                    is_multiheaded: false,
                    is_rear_dualheaded: false,
                    is_helicopter: false,
                    airport_pos: 0,
                    airport_previous_pos: 0,
                    airport_state: 0,
                    airport_targetairport: 0,
                    aircraft_crashed_counter: 0,
                    aircraft_number_consecutive_turns: 0,
                    aircraft_turn_counter: 0,
                    aircraft_flags: 0,
                    aircraft_rotor_speed: 0,
                },
                SavVehicle {
                    sav_id: 2,
                    owner: 0,
                    unit_number: 0,
                    next_sav_id: None,
                    next_shared_sav_id: None,
                    group_id: None,
                    timetable_start: 0,
                    current_order_time: 0,
                    timetable_lateness: 0,
                    depot_unbunching_last_departure: 0,
                    depot_unbunching_next_departure: 0,
                    round_trip_time: 0,
                    vehicle_flags: 0,
                    random_bits: 0,
                    waiting_random_triggers: 0,
                    last_station_visited: None,
                    last_loading_station: None,
                    last_loading_tick: 0,
                    service_interval: 150,
                    reliability: 8_500,
                    reliability_spd_dec: crate::engine::DEFAULT_RELIABILITY_SPD_DEC,
                    breakdown_ctr: 0,
                    breakdown_delay: 0,
                    breakdowns_since_last_service: 0,
                    breakdown_chance: 0,
                    profit_this_year: 0,
                    profit_last_year: 0,
                    order_list_id: None,
                    kind: SavVehicleKind::RoadVehicle,
                    name: None,
                    pos: crate::TileCoord::new(7, 7),
                    raw_tile: crate::TileCoord::new(7, 7),
                    dest: Some(crate::TileCoord::new(7, 7)),
                    progress: 0,
                    motion_counter: 0,
                    x_pos: 7 * 16,
                    y_pos: 7 * 16,
                    z_pos: 0,
                    cur_speed: 0,
                    subspeed: 0,
                    acceleration: 0,
                    sprite_num: 0,
                    road_state: 0,
                    road_frame: 0,
                    road_blocked_ctr: 0,
                    road_overtaking: 0,
                    road_overtaking_ctr: 0,
                    road_crashed_ctr: 0,
                    road_reverse_ctr: 0,
                    road_gv_flags: 0,
                    road_path: Vec::new(),
                    train_crash_anim_pos: 0,
                    train_force_proceed: 0,
                    train_track: 0,
                    train_flags: 0,
                    train_gv_flags: 0,
                    train_wait_counter: 0,
                    ship_state: 0,
                    ship_rotation: 0,
                    ship_flags: 0,
                    ship_path: Vec::new(),
                    ship_track: 0,
                    direction: 0,
                    engine_type: 0,
                    cargo_type: 5,
                    cargo_subtype: 0,
                    cargo: 0,
                    cargo_capacity: 0,
                    aircraft_mail_capacity: 0,
                    aircraft_mail_cargo: 0,
                    aircraft_mail_packet_ids: Vec::new(),
                    aircraft_mail_age_counter: 0,
                    refit_capacity: 0,
                    cargo_packet_ids: Vec::new(),
                    cargo_action_counts: [0; 4],
                    cargo_age_counter: 0,
                    age_days: 0,
                    economy_age_days: 0,
                    max_age_days: 0,
                    date_of_last_service: 0,
                    date_of_last_service_newgrf: 0,
                    build_year: 0,
                    load_unload_ticks: 0,
                    cargo_paid_for: 0,
                    value: 0,
                    orders: Vec::new(),
                    current_order: 0,
                    cur_implicit_order_index: 0,
                    current_order_state: crate::vehicle::VehicleOrderRuntime {
                        order_type: 0,
                        flags: 0,
                        dest: 0,
                        refit_cargo: 0xFF,
                        wait_time: 0,
                        travel_time: 0,
                        max_speed: u16::MAX,
                    },
                    day_counter: 0,
                    tick_counter: 0,
                    running_ticks: 0,
                    running: true,
                    is_wagon: false,
                    is_multiheaded: false,
                    is_rear_dualheaded: false,
                    is_helicopter: false,
                    airport_pos: 0,
                    airport_previous_pos: 0,
                    airport_state: 0,
                    airport_targetairport: 0,
                    aircraft_crashed_counter: 0,
                    aircraft_number_consecutive_turns: 0,
                    aircraft_turn_counter: 0,
                    aircraft_flags: 0,
                    aircraft_rotor_speed: 0,
                },
                SavVehicle {
                    sav_id: 3,
                    owner: 0,
                    unit_number: 0,
                    next_sav_id: None,
                    next_shared_sav_id: None,
                    group_id: None,
                    timetable_start: 0,
                    current_order_time: 0,
                    timetable_lateness: 0,
                    depot_unbunching_last_departure: 0,
                    depot_unbunching_next_departure: 0,
                    round_trip_time: 0,
                    vehicle_flags: 0,
                    random_bits: 0,
                    waiting_random_triggers: 0,
                    last_station_visited: None,
                    last_loading_station: None,
                    last_loading_tick: 0,
                    service_interval: 150,
                    reliability: 8_500,
                    reliability_spd_dec: crate::engine::DEFAULT_RELIABILITY_SPD_DEC,
                    breakdown_ctr: 0,
                    breakdown_delay: 0,
                    breakdowns_since_last_service: 0,
                    breakdown_chance: 0,
                    profit_this_year: 0,
                    profit_last_year: 0,
                    order_list_id: None,
                    kind: SavVehicleKind::Train,
                    name: None,
                    pos: crate::TileCoord::new(5, 5),
                    raw_tile: crate::TileCoord::new(5, 5),
                    dest: Some(crate::TileCoord::new(5, 5)),
                    progress: 0,
                    motion_counter: 0,
                    x_pos: 5 * 16,
                    y_pos: 5 * 16,
                    z_pos: 0,
                    cur_speed: 0,
                    subspeed: 0,
                    acceleration: 0,
                    sprite_num: 0,
                    road_state: 0,
                    road_frame: 0,
                    road_blocked_ctr: 0,
                    road_overtaking: 0,
                    road_overtaking_ctr: 0,
                    road_crashed_ctr: 0,
                    road_reverse_ctr: 0,
                    road_gv_flags: 0,
                    road_path: Vec::new(),
                    train_crash_anim_pos: 0,
                    train_force_proceed: 0,
                    train_track: 0,
                    train_flags: 0,
                    train_gv_flags: 0,
                    train_wait_counter: 0,
                    ship_state: 0,
                    ship_rotation: 0,
                    ship_flags: 0,
                    ship_path: Vec::new(),
                    ship_track: 0,
                    direction: 0,
                    engine_type: 0,
                    cargo_type: 9,
                    cargo_subtype: 0,
                    cargo: 0,
                    cargo_capacity: 0,
                    aircraft_mail_capacity: 0,
                    aircraft_mail_cargo: 0,
                    aircraft_mail_packet_ids: Vec::new(),
                    aircraft_mail_age_counter: 0,
                    refit_capacity: 0,
                    cargo_packet_ids: Vec::new(),
                    cargo_action_counts: [0; 4],
                    cargo_age_counter: 0,
                    age_days: 0,
                    economy_age_days: 0,
                    max_age_days: 0,
                    date_of_last_service: 0,
                    date_of_last_service_newgrf: 0,
                    build_year: 0,
                    load_unload_ticks: 0,
                    cargo_paid_for: 0,
                    value: 0,
                    orders: Vec::new(),
                    current_order: 0,
                    cur_implicit_order_index: 0,
                    current_order_state: crate::vehicle::VehicleOrderRuntime {
                        order_type: 0,
                        flags: 0,
                        dest: 0,
                        refit_cargo: 0xFF,
                        wait_time: 0,
                        travel_time: 0,
                        max_speed: u16::MAX,
                    },
                    day_counter: 0,
                    tick_counter: 0,
                    running_ticks: 0,
                    running: true,
                    is_wagon: true,
                    is_multiheaded: false,
                    is_rear_dualheaded: false,
                    is_helicopter: false,
                    airport_pos: 0,
                    airport_previous_pos: 0,
                    airport_state: 0,
                    airport_targetairport: 0,
                    aircraft_crashed_counter: 0,
                    aircraft_number_consecutive_turns: 0,
                    aircraft_turn_counter: 0,
                    aircraft_flags: 0,
                    aircraft_rotor_speed: 0,
                },
            ],
            companies: Vec::new(),
            money: Some(123_456),
            company_colour: Some(9),
            station_index: std::collections::HashMap::new(),
            road_stop_station_data: std::collections::HashMap::new(),
            game_time: None,
            random_state: None,
            climate: crate::Climate::Temperate,
            snow_line_height: crate::world_gen::DEF_SNOW_LINE_HEIGHT,
            construction: crate::ConstructionSettings::default(),
            pathfinding: crate::PathfindingSettings::default(),
            train_acceleration_model: crate::engine::TrainAccelerationModel::Realistic,
            freight_trains: 1,
            road_vehicle_acceleration_model: crate::engine::RoadVehicleAccelerationModel::Realistic,
            station_noise_level: false,
            serve_neutral_industries: true,
            vehicle_breakdowns: 2,
            selectgoods: true,
            no_servicing_if_no_breakdowns: true,
            subsidy_duration: 1,
            subsidy_multiplier: 1,
            disasters_enabled: true,
            town_council_tolerance: crate::town::TownCouncilTolerance::default(),
            using_wallclock_units: false,
            economy_type: crate::economy::EconomyType::default(),
            town_growth_rate: crate::town::DEFAULT_TOWN_GROWTH_RATE_SETTING,
            inflation_enabled: true,
            recessions_enabled: false,
            global_economy: crate::economy::GlobalEconomy::new(),
            industry_builder: crate::industry_builder::IndustryBuildData::new(),
            vehicle_groups: Vec::new(),
            autoreplace_rules: Vec::new(),
            newgrf_stack: Vec::new(),
            objects: Vec::new(),
            dept_raw_chunk: None,
            object_mappings: Vec::new(),
            vehs_raw_chunk: None,
            ordl_raw_chunk: None,
            stnn_raw_chunk: None,
            city_raw_chunk: None,
            indy_raw_chunk: None,
            ibld_raw_chunk: None,
            itbl_raw_chunk: None,
            pats_raw_chunk: None,
            ecmy_raw_chunk: None,
            capy_raw_chunk: None,
            plyr_raw_chunk: None,
            grps_raw_chunk: None,
            ernw_raw_chunk: None,
            lgrp_raw_chunk: None,
            ngrf_raw_chunk: None,
            date_raw_chunk: None,
            capa_raw_chunk: None,
            opaque_chunks: Vec::new(),
        };
        let state = GameState::from_sav_game(sav);
        assert_eq!(state.stations.len(), 2);
        assert_eq!(state.stations[0].stop_kind, StopKind::RailStation);
        assert_eq!(state.stations[0].name.as_deref(), Some("Estación Norte"));
        assert_eq!(state.towns.len(), 1);
        assert_eq!(state.towns[0].name, "Springfield");
        assert_eq!(state.economy.money, 123_456);
        assert_eq!(state.company_colour, 9);
        assert_eq!(state.vehicles.len(), 4);
        assert_eq!(state.vehicles[0].kind, VehicleKind::Train);
        assert_eq!(state.vehicles[1].kind, VehicleKind::Bus);
        assert_eq!(state.vehicles[2].kind, VehicleKind::Truck);
        assert_eq!(state.vehicles[1].reliability, 1_297);
        assert_eq!(state.vehicles[0].next_unit, Some(3));
        assert!(state.vehicles[0].timetable_started);
        assert!(state.vehicles[0].timetable_autofill);
        assert_eq!(state.vehicles[0].vehicle_flags, 0b1_1000);
        assert_eq!(state.vehicles[0].service_interval_days, 150);
        assert_eq!(state.vehicles[3].prev_unit, Some(0));
        assert_eq!(state.map.get_kind(forest_gap), Some(TileKind::Forest));
        let imported_airport = state
            .stations
            .iter()
            .find(|station| station.ottd_station_id == Some(1))
            .expect("integrated airport station");
        assert_eq!(imported_airport.stop_kind, StopKind::RailStation);
        assert_eq!(imported_airport.airport_newgrf_spec_id, Some(10));
        assert_eq!(imported_airport.airport_layout, 3);
        assert_eq!(imported_airport.airport_rotation, 6);
        assert_eq!(imported_airport.airport_tiles, vec![airport_tile]);
        assert_eq!(state.map.get_kind(airport_tile), Some(TileKind::Airport));
        assert_eq!(state.map.get(airport_tile).map(|tile| tile.m5), Some(14));
    }
}
