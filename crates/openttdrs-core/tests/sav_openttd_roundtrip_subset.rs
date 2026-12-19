//! Assert del subconjunto #226 tras re-guardado por OpenTTD oficial.
//!
//! Activado solo si `OPENTTDRS_ROUNDTRIP_SAV` apunta a un `.sav` (típicamente
//! el output de `scripts/roundtrip_sav_openttd.sh`). Sin env → test ignored.

#![allow(clippy::expect_used)]

use openttdrs_core::{
    COMPANY_LIVERY_FLAG_PRIMARY, COMPANY_LIVERY_FLAG_SECONDARY, CompanyLivery,
    INDUSTRY_HISTORY_RECORDS, SavVehicleKind,
    flow_stat::{CargoDistPerCargoSettings, DistributionType},
    sav,
};

/// #371: ejecutar sobre el SAV que OpenTTD re-guardó después del renombrado
/// producido por `native_company_rename_preserves_other_plyr_fields`.
#[test]
#[ignore = "requiere OPENTTDRS_ROUNDTRIP_SAV re-guardado por OpenTTD dedicado"]
fn openttd_resaved_preserves_renamed_company() {
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV").expect("SAV re-guardado requerido");
    let bytes = std::fs::read(path).expect("leer SAV re-guardado");
    let game = sav::load(&bytes).expect("cargar SAV re-guardado");
    assert_eq!(game.companies.len(), 1);
    assert_eq!(
        game.companies[0].name.as_deref(),
        Some("Transportes del Sur y del Litoral")
    );
}

/// #372: ejecutar sobre el SAV que OpenTTD re-guardó después de añadir un
/// `PersistentStorage` de pueblo y su referencia `CITY.psa_list`.
#[test]
#[ignore = "requiere OPENTTDRS_ROUNDTRIP_SAV re-guardado por OpenTTD dedicado"]
fn openttd_resaved_preserves_added_town_psa_list() {
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV").expect("SAV re-guardado requerido");
    let bytes = std::fs::read(path).expect("leer SAV re-guardado");
    let game = sav::load(&bytes).expect("cargar SAV re-guardado");
    let storage = game
        .persistent_storages
        .iter()
        .find(|storage| storage.grfid == 0xD1CE_BA5E)
        .expect("PSAC nuevo preservado");
    assert_eq!(storage.storage.get(7), Some(&0xCAFE_BABE));
    assert!(
        game.town_persistent_storage_ids
            .values()
            .any(|ids| ids.contains(&storage.storage_id)),
        "algún CITY.psa_list conserva la referencia al PSAC nuevo"
    );
}

/// #373: ejecutar sobre el SAV que OpenTTD re-guardó después de añadir una
/// entrada `CITY.supplied` con su lista interna de historial.
#[test]
#[ignore = "requiere OPENTTDRS_ROUNDTRIP_SAV re-guardado por OpenTTD dedicado"]
fn openttd_resaved_preserves_added_town_supplied_entry() {
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV").expect("SAV re-guardado requerido");
    let bytes = std::fs::read(path).expect("leer SAV re-guardado");
    let game = sav::load(&bytes).expect("cargar SAV re-guardado");
    let supplied = game
        .towns
        .iter()
        .flat_map(|town| &town.supplied_cargo)
        .map(|entry| {
            (
                entry.cargo,
                entry
                    .history
                    .iter()
                    .map(|sample| (sample.production, sample.transported))
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    assert!(
        supplied.iter().any(|(_, history)| {
            history.len() == 61 && history.starts_with(&[(123, 45), (678, 90)])
        }),
        "OpenTTD conserva y normaliza los 61 registros de CITY.supplied: {supplied:?}"
    );
}

/// #374: ejecutar sobre el SAV que OpenTTD re-guardó después de normalizar
/// ambos historiales de carga de `INDY` a los 61 registros nativos.
#[test]
#[ignore = "requiere OPENTTDRS_ROUNDTRIP_SAV re-guardado por OpenTTD dedicado"]
fn openttd_resaved_preserves_normalized_indy_histories() {
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV").expect("SAV re-guardado requerido");
    let bytes = std::fs::read(path).expect("leer SAV re-guardado");
    let game = sav::load(&bytes).expect("cargar SAV re-guardado");
    assert!(game.industries.iter().any(|industry| {
        industry.accepted.iter().any(|entry| {
            entry.history.len() == INDUSTRY_HISTORY_RECORDS
                && entry
                    .history
                    .first()
                    .is_some_and(|sample| sample.accepted == 123 && sample.waiting == 0)
        })
    }));
    assert!(game.industries.iter().any(|industry| {
        industry.produced.iter().any(|entry| {
            entry.history.len() == INDUSTRY_HISTORY_RECORDS
                && entry
                    .history
                    .first()
                    .is_some_and(|sample| sample.production == 456 && sample.transported == 78)
        })
    }));
}

#[test]
fn openttd_resaved_preserves_declared_subset() {
    let Ok(path) = std::env::var("OPENTTDRS_ROUNDTRIP_SAV") else {
        eprintln!("skip: OPENTTDRS_ROUNDTRIP_SAV no definido");
        return;
    };
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));

    if game.version == 368 && std::env::var_os("OPENTTDRS_ROUNDTRIP_VANILLA_LABELS").is_some() {
        assert_eq!(game.rail_type_labels.first(), Some(&(0, *b"RAIL")));
        assert_eq!(game.road_type_labels.first(), Some(&(0, *b"ROAD")));
    }
    let (w, h) = game.map.dimensions();
    assert!(w >= 64 && h >= 64, "dims mapa {w}x{h}");
    assert!(
        !game.stations.is_empty(),
        "subconjunto: ≥1 estación (hay {})",
        game.stations.len()
    );
    assert!(
        game.vehicles
            .iter()
            .any(|v| v.kind == SavVehicleKind::Train),
        "subconjunto: ≥1 tren"
    );
    assert!(game.money.is_some(), "subconjunto: dinero PLYR");
    assert!(game.game_time.is_some(), "subconjunto: tick/DATE presente");
    // Industria y ROAD son parte del fixture rico; no exigir si el .sav es más pobre.
    if let Ok(strict) = std::env::var("OPENTTDRS_ROUNDTRIP_STRICT")
        && (strict == "1" || strict.eq_ignore_ascii_case("true"))
    {
        assert!(!game.industries.is_empty(), "strict: ≥1 industria");
        assert!(
            game.vehicles
                .iter()
                .any(|v| v.kind == SavVehicleKind::RoadVehicle),
            "strict: ≥1 ROAD vehicle"
        );
    }
}

/// Contrato opcional usado por el smoke de `PLYR.liveries`: la entrada de
/// prueba se exporta como bus de dos colores, `OpenTTD` la re-guarda y el
/// importador debe verla sin degradarla.
#[test]
fn openttd_resaved_preserves_requested_company_livery() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_LIVERY").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke de libreas");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let livery = game
        .companies
        .first()
        .and_then(|company| company.liveries.get(14))
        .copied();
    assert_eq!(
        livery,
        Some(CompanyLivery {
            in_use: COMPANY_LIVERY_FLAG_PRIMARY | COMPANY_LIVERY_FLAG_SECONDARY,
            colour1: 7,
            colour2: 11,
        })
    );
}

/// Contrato opcional para la identidad visual nativa de compañía. El fixture
/// rico escribe una presidenta y un rostro válido; OpenTTD debe poder
/// re-guardarlos sin randomizarlos ni perder sus bits.
#[test]
fn openttd_resaved_preserves_requested_company_manager_identity() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_MANAGER_IDENTITY").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke de identidad");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.president_name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(company.manager_face, Some(1 << 7));
    assert_eq!(company.manager_face_style.as_deref(), Some("modern"));
}

/// Contrato opcional de estado operativo de compañía. `money_fraction` es el
/// residuo monetario sub-entero y `block_preview` impide previews exclusivas
/// durante una cantidad de trimestres; ambos son bytes nativos de `PLYR`, no
/// valores visuales derivados.
#[test]
fn openttd_resaved_preserves_requested_company_preview_state() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_PREVIEW_STATE").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.money_fraction, Some(197));
    assert_eq!(company.block_preview, Some(19));
}

/// Contrato opcional de años de inauguración. El año económico y el calendario
/// pueden diferir en el modo wallclock, por lo que el writer debe conservar
/// ambos `SLE_INT32` de `PLYR` de forma independiente.
#[test]
fn openttd_resaved_preserves_requested_company_inauguration_years() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_INAUGURATION").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.inaugurated_year, Some(1967));
    assert_eq!(company.inaugurated_year_calendar, Some(2067));
}

/// Contrato opcional para los dos `TileIndex` de ciclo de vida de compañía.
/// El fixture usa índices dentro de su mapa 64×64; esta prueba acredita que
/// OpenTTD los conserva al re-guardar, no que el runtime propio ya construya
/// una sede o actualice la última construcción.
#[test]
fn openttd_resaved_preserves_requested_company_location_metadata() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_LOCATION").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).expect("leer SAV re-guardado");
    let game = sav::load(&raw).expect("import openttdrs");
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.hq_tile, Some(1_038));
    assert_eq!(company.last_build_tile, Some(1_300));
}

/// Contrato opcional para el bloque pasivo de bancarrota. La máscara queda en
/// cero para que OpenTTD no inicie una negociación durante el smoke; timeout
/// y valor no triviales prueban los tipos firmados y de 64 bits del wire.
#[test]
fn openttd_resaved_preserves_requested_company_passive_bankruptcy_state() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_BANKRUPTCY").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).expect("leer SAV re-guardado");
    let game = sav::load(&raw).expect("import openttdrs");
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.bankruptcy_asked, Some(0));
    assert_eq!(company.bankruptcy_timeout, Some(-17));
    assert_eq!(company.bankruptcy_value, Some(87_654_321));
}

/// Contrato opcional para los cupos 16.16 de paisajismo. El fixture usa el
/// burst saturado por defecto (`4096 << 16`), de modo que los ticks que ejecuta
/// OpenTTD durante el smoke no cambian los valores antes del re-guardado.
#[test]
fn openttd_resaved_preserves_requested_company_landscaping_limits() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_LANDSCAPING").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).expect("leer SAV re-guardado");
    let game = sav::load(&raw).expect("import openttdrs");
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    const SATURATED_DEFAULT: u32 = 4096 << 16;
    assert_eq!(company.terraform_limit, Some(SATURATED_DEFAULT));
    assert_eq!(company.clear_limit, Some(SATURATED_DEFAULT));
    assert_eq!(company.tree_limit, Some(SATURATED_DEFAULT));
}

/// Contrato opcional para las 39 entradas firmadas de `yearly_expenses`.
/// La secuencia alterna valores negativos/positivos y cubre ambos extremos,
/// sin pedir al runtime que calcule o rote el historial anual.
#[test]
fn openttd_resaved_preserves_requested_company_yearly_expenses() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_YEARLY_EXPENSES").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).expect("leer SAV re-guardado");
    let game = sav::load(&raw).expect("import openttdrs");
    let expenses = game
        .companies
        .first()
        .and_then(|company| company.yearly_expenses.as_deref())
        .expect("yearly_expenses de compañía activa tras re-guardado OpenTTD");
    assert_eq!(expenses.len(), 39);
    assert_eq!(&expenses[..3], &[-19_000, -18_000, -17_000]);
    assert_eq!(expenses[19], 0);
    assert_eq!(expenses[38], 19_000);
}

/// Contrato opcional para la struct-list `PLYR.allow_list`. Las claves se
/// conservan como strings opacos: acredita interoperabilidad SAV, no que el
/// runtime propio ya autorice clientes de red.
#[test]
fn openttd_resaved_preserves_requested_company_allow_list() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_ALLOW_LIST").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PLYR");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(
        company.allow_list,
        [
            "ed25519:fixture-public-key-alpha",
            "ed25519:fixture-public-key-bravo"
        ]
    );
}

/// Contrato opcional para PATS.order.selectgoods. El fixture rico lo emite
/// como false, de modo que la regresión prueba el valor no-default que
/// modifica realmente MoveGoodsToStation, no sólo la presencia del header.
#[test]
fn openttd_resaved_preserves_requested_selectgoods() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_SELECTGOODS").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert!(
        !game.selectgoods,
        "OpenTTD debe re-guardar PATS.order.selectgoods = false"
    );
}

/// #384: el fixture rico desactiva la unión distante de estaciones. El
/// dedicated debe mantener el booleano de `PATS` al re-guardar, y el core lo
/// convierte en la misma política que usa `Command::JoinStations`.
#[test]
fn openttd_resaved_preserves_requested_distant_join_stations() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_DISTANT_JOIN_STATIONS").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert!(
        !game.construction.distant_join_stations,
        "OpenTTD debe re-guardar PATS.station.distant_join_stations = false"
    );
}

/// #385: el fixture rico desactiva `vehicle.wagon_speed_limits`. OpenTTD debe
/// conservar el booleano PATS al re-guardar, y el core lo usa al reconstruir
/// la velocidad máxima de los consistes.
#[test]
fn openttd_resaved_preserves_requested_wagon_speed_limits() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_WAGON_SPEED_LIMITS").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert!(
        !game.construction.wagon_speed_limits,
        "OpenTTD debe re-guardar PATS.vehicle.wagon_speed_limits = false"
    );
}

/// #386: el fixture rico desactiva `vehicle.disable_elrails`. OpenTTD debe
/// conservar el booleano PATS al re-guardar.
#[test]
fn openttd_resaved_preserves_requested_disable_elrails() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_DISABLE_ELRAILS").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert!(
        game.construction.disable_elrails,
        "OpenTTD debe re-guardar PATS.vehicle.disable_elrails = true"
    );
}

/// #388: el fixture rico usa el divisor rápido `vehicle.plane_speed = 2`.
/// OpenTTD debe conservar el `UINT8` PATS al re-guardar.
#[test]
fn openttd_resaved_preserves_requested_plane_speed() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_PLANE_SPEED").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert_eq!(
        game.construction.plane_speed, 2,
        "OpenTTD debe re-guardar PATS.vehicle.plane_speed = 2"
    );
}

/// #533: el fixture rico usa `game_creation.oil_refinery_limit = 48`.
/// OpenTTD debe conservar el `UINT8` PATS al re-guardar.
#[test]
fn openttd_resaved_preserves_requested_oil_refinery_limit() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_OIL_REFINERY_LIMIT").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert_eq!(
        game.construction.oil_refinery_limit, 48,
        "OpenTTD debe re-guardar PATS.game_creation.oil_refinery_limit = 48"
    );
}

/// #387: el fixture rico usa el nivel reducido de `vehicle.plane_crashes`.
/// OpenTTD debe conservar el `UINT8` PATS al re-guardar.
#[test]
fn openttd_resaved_preserves_requested_plane_crashes() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_PLANE_CRASHES").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke PATS");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert_eq!(
        game.construction.plane_crashes, 1,
        "OpenTTD debe re-guardar PATS.vehicle.plane_crashes = 1"
    );
}

/// #383: el fixture rico usa valores no-default para todos los campos
/// linkgraph que OpenTTD persiste en PATS. El dedicated los carga y guarda
/// antes de que este importador compruebe tanto el wire como los cuatro
/// selectores por clase.
#[test]
fn openttd_resaved_preserves_requested_linkgraph_settings() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_LINKGRAPH_SETTINGS").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke linkgraph");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).expect("import openttdrs");
    assert_eq!(
        game.cargo_dist.per_cargo,
        Some(CargoDistPerCargoSettings {
            recalc_interval_seconds: 6,
            recalc_time_seconds: 31,
            distribution_pax: DistributionType::Symmetric,
            distribution_mail: DistributionType::Asymmetric,
            distribution_armoured: DistributionType::Manual,
            distribution_default: DistributionType::Asymmetric,
            accuracy: 31,
            demand_size: 85,
            demand_distance: 135,
            short_path_saturation: 175,
        })
    );
}

/// Contrato opcional para el límite de préstamo individual. OpenTTD representa
/// el default con `INT64_MIN`, pero una compañía marcada por deity conserva un
/// valor concreto incluso si cambia el límite global por inflación.
#[test]
fn openttd_resaved_preserves_requested_company_max_loan_override() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_MAX_LOAN").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke de max_loan");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    assert_eq!(company.max_loan, Some(450_000));
}

/// Contrato opcional para `PLYR.cur_economy`/`old_economy`. El fixture mínimo
/// de writer contiene un trimestre abierto y uno cerrado; `OpenTTD` debe
/// re-guardarlos sin perder importe, desglose de carga ni orden de historial.
#[test]
fn openttd_resaved_preserves_requested_company_quarterly_history() {
    if std::env::var("OPENTTDRS_ROUNDTRIP_REQUIRE_COMPANY_QUARTERLY_HISTORY").as_deref() != Ok("1")
    {
        return;
    }
    let path = std::env::var("OPENTTDRS_ROUNDTRIP_SAV")
        .expect("OPENTTDRS_ROUNDTRIP_SAV requerido para el smoke de historial");
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("leer {path}: {e}"));
    let game = sav::load(&raw).unwrap_or_else(|e| panic!("import openttdrs: {e}"));
    let company = game
        .companies
        .first()
        .expect("PLYR de compañía activa tras re-guardado OpenTTD");
    let current = company.cur_economy.as_ref().expect("cur_economy presente");
    assert_eq!(current.income, 900);
    assert_eq!(current.expenses, -400);
    assert_eq!(&current.delivered_cargo[..2], &[3, 4]);
    assert_eq!(company.old_economy.len(), 1);
    assert_eq!(company.old_economy[0].income, 1_200);
    assert_eq!(company.old_economy[0].performance_history, 456);
    assert_eq!(&company.old_economy[0].delivered_cargo[..2], &[4, 5]);
}
