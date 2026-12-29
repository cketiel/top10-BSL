use serde::{Deserialize, Serialize};

/// Region of the ranking. The order matches the row of tabs of the widget.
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
    /// Order of the filter tabs: P, T, Z.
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
    /// UUID of the player in the BSL.
    pub id: String,
    pub name: String,
    pub race: Race,
    /// Lowercase ISO-2 code ("pl", "us"…); empty if there is no country.
    pub flag: String,
    pub rating: f32,
    /// Rating change in their last match ("Last" column).
    pub last_change: Option<f32>,
}

/// A complete download: the Top 10 active players of each region.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub source: String,
    /// Text ready to show under the title.
    pub updated: String,
    /// All the active players of each region, by rating (the widget filters the race and cuts at 10).
    pub lists: [Vec<Player>; 4],
    /// false in old caches, which only stored 10 per region: it forces a new download.
    #[serde(default)]
    pub full: bool,
}

pub const TOP: usize = 10;

impl Snapshot {
    /// The first 10 of a region, optionally of a single race.
    pub fn top(&self, region: Region, race: Option<Race>) -> Vec<Player> {
        self.lists[region.index()]
            .iter()
            .filter(|p| race.is_none_or(|r| p.race == r))
            .take(TOP)
            .cloned()
            .collect()
    }

    /// Records how the data was obtained ("BSL · curl.exe").
    pub fn via(mut self, method: &str) -> Self {
        self.source = format!("{} · {method}", self.source);
        self
    }
}
