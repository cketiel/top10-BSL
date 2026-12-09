use serde::{Deserialize, Serialize};

/// Región del ranking. El orden coincide con la fila de pestañas del widget.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Region {
    #[default]
    World,
    Europe,
    NorthAmerica,
    SouthAmerica,
}

impl Region {
    pub const ALL: [Region; 4] = [Region::World, Region::Europe, Region::NorthAmerica, Region::SouthAmerica];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Region::World => "World",
            Region::Europe => "Europe",
            Region::NorthAmerica => "North America",
            Region::SouthAmerica => "South America",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
pub enum Race {
    Protoss,
    Terran,
    Zerg,
    #[default]
    Random,
}

impl Race {
    /// Orden de las pestañas del filtro: P, T, Z.
    pub const PLAYABLE: [Race; 3] = [Race::Protoss, Race::Terran, Race::Zerg];

    pub fn parse(text: &str) -> Race {
        match text.to_ascii_uppercase().as_str() {
            "PROTOSS" => Race::Protoss,
            "TERRAN" => Race::Terran,
            "ZERG" => Race::Zerg,
            _ => Race::Random,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    /// UUID del jugador en la BSL.
    pub id: String,
    pub name: String,
    pub race: Race,
    /// Código ISO-2 en minúsculas («pl», «us»…); vacío si no tiene país.
    pub flag: String,
    pub rating: f32,
    /// Cambio de rating en su último partido (columna «Last»).
    pub last_change: Option<f32>,
}

/// Una descarga completa: el Top 10 de jugadores activos de cada región.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub source: String,
    /// Texto listo para mostrar bajo el título.
    pub updated: String,
    /// Todos los jugadores activos de cada región, por rating (el widget filtra la raza y corta en 10).
    pub lists: [Vec<Player>; 4],
    /// false en las cachés antiguas, que solo guardaban 10 por región: obliga a descargar de nuevo.
    #[serde(default)]
    pub full: bool,
}

pub const TOP: usize = 10;

impl Snapshot {
    /// Los 10 primeros de una región, opcionalmente de una sola raza.
    pub fn top(&self, region: Region, race: Option<Race>) -> Vec<Player> {
        self.lists[region.index()]
            .iter()
            .filter(|p| race.is_none_or(|r| p.race == r))
            .take(TOP)
            .cloned()
            .collect()
    }

    /// Anota por qué vía se obtuvieron los datos («BSL · curl.exe»).
    pub fn via(mut self, method: &str) -> Self {
        self.source = format!("{} · {method}", self.source);
        self
    }
}
