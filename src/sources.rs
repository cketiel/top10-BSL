//! Fuente del ranking: la API pública que usa la propia web de la BSL
//! (bombasticstarleague.com/rankings).

use serde_json::Value;

use crate::model::{Player, Race, Region, Snapshot};
use crate::{countries, http};

/// Una sola petición (~41 KB) trae a todos los jugadores con rating; la web filtra en el navegador.
pub const API_URL: &str = "https://zk64gelb20.execute-api.us-east-1.amazonaws.com/dev/v1/rankings?type=rating";

/// Orden: vía simple (WinHTTP), `curl.exe` (truco 1), PowerShell (truco 2) y WebView2 oculto
/// (truco 3). No hay respaldo externo: la BSL es la única fuente oficial de su ranking.
pub fn fetch() -> Result<Snapshot, String> {
    let mut errors = Vec::new();
    let transports: [(&str, http::Getter); 3] = [
        ("WinHTTP", http::get),
        ("curl.exe", http::get_curl),
        ("PowerShell", http::get_powershell),
    ];
    for (name, get) in transports {
        let result = get(API_URL).and_then(|r| {
            if r.status != 200 {
                return Err(format!("HTTP {}", r.status));
            }
            serde_json::from_slice::<Value>(&r.body).map_err(|e| e.to_string()).and_then(|v| parse(&v))
        });
        match result {
            Ok(snapshot) => return Ok(snapshot.via(name)),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    match crate::webview::fetch().and_then(|text| {
        serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()).and_then(|v| parse(&v))
    }) {
        Ok(snapshot) => Ok(snapshot.via("WebView2")),
        Err(e) => {
            errors.push(format!("WebView2: {e}"));
            Err(errors.join(" · "))
        }
    }
}

/// Igual que la web: solo jugadores activos (`active`), filtrados por región y en el orden de la
/// API (por rating); el puesto es la posición dentro de la región.
pub fn parse(value: &Value) -> Result<Snapshot, String> {
    let rows = value.as_array().ok_or("respuesta sin lista de jugadores")?;
    let mut snapshot = Snapshot { source: "BSL".into(), ..Default::default() };
    let mut newest = String::new();
    let mut ranked: Vec<(u64, Player, Option<Region>)> = Vec::new();
    for p in rows {
        if p["active"].as_bool() != Some(true) {
            continue;
        }
        let Some(rating) = p["rating"].as_f64() else { continue };
        if let Some(played) = p["lastPlayedAt"].as_str() {
            if played > newest.as_str() {
                newest = played.to_string();
            }
        }
        let alpha2 = p["country"].as_str().and_then(countries::alpha2);
        let player = Player {
            id: p["playerId"].as_str().unwrap_or("").to_string(),
            name: p["playerName"].as_str().unwrap_or("?").to_string(),
            race: Race::parse(p["race"].as_str().unwrap_or("")),
            flag: alpha2.map(|c| c.to_ascii_lowercase()).unwrap_or_default(),
            rating: rating as f32,
            last_change: p["lastChange"].as_f64().map(|c| c as f32),
        };
        let rank = p["rank"].as_u64().unwrap_or(u64::MAX);
        ranked.push((rank, player, alpha2.and_then(countries::region)));
    }
    if ranked.is_empty() {
        return Err("lista vacía".into());
    }
    ranked.sort_by_key(|(rank, _, _)| *rank);
    for region in Region::ALL {
        snapshot.lists[region.index()] = ranked
            .iter()
            .filter(|(_, _, r)| region == Region::World || *r == Some(region))
            .map(|(_, p, _)| p.clone())
            .collect();
    }
    snapshot.full = true;
    snapshot.updated = match pretty_date(&newest) {
        Some(date) => format!("Last match: {date}"),
        None => "bombasticstarleague.com".into(),
    };
    Ok(snapshot)
}

/// «2026-11-29T23:44:16.096933Z» → «29 Nov 2026, 23:44 UTC».
fn pretty_date(iso: &str) -> Option<String> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (date, time) = iso.split_once('T')?;
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?.parse::<usize>().ok()?, parts.next()?.parse::<u32>().ok()?);
    let month = MONTHS.get(month.checked_sub(1)?)?;
    let hm = time.get(..5)?;
    Some(format!("{day} {month} {year}, {hm} UTC"))
}

#[cfg(test)]
mod tests {
    use crate::http;

    fn check(snapshot: &crate::model::Snapshot) {
        println!("{} · {}", snapshot.source, snapshot.updated);
        for (region, list) in crate::model::Region::ALL.iter().zip(&snapshot.lists) {
            println!("— {}", region.label());
            for (i, p) in list.iter().take(crate::model::TOP).enumerate() {
                println!("{:>2}. {:?} {} [{}] {} {:?}", i + 1, p.race, p.name, p.flag, p.rating, p.last_change);
            }
            assert!(list.len() >= crate::model::TOP);
        }
    }

    fn via(get: http::Getter) -> crate::model::Snapshot {
        let r = get(super::API_URL).unwrap();
        assert_eq!(r.status, 200);
        super::parse(&serde_json::from_slice(&r.body).unwrap()).unwrap()
    }

    #[test]
    fn dates() {
        assert_eq!(super::pretty_date("2026-11-29T23:44:16.096933Z").unwrap(), "29 Nov 2026, 23:44 UTC");
    }

    #[test]
    #[ignore = "hace peticiones reales"]
    fn winhttp() {
        check(&via(http::get));
    }

    #[test]
    #[ignore = "hace peticiones reales"]
    fn curl() {
        check(&via(http::get_curl));
    }

    #[test]
    #[ignore = "hace peticiones reales"]
    fn powershell() {
        check(&via(http::get_powershell));
    }

    #[test]
    #[ignore = "hace peticiones reales"]
    fn webview() {
        let text = crate::webview::fetch().unwrap();
        check(&super::parse(&serde_json::from_str(&text).unwrap()).unwrap());
    }

    #[test]
    #[ignore = "hace peticiones reales"]
    fn unknown_countries() {
        let r = http::get(super::API_URL).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        let mut missing: Vec<&str> = v
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["country"].as_str())
            .filter(|c| crate::countries::alpha2(c).is_none())
            .collect();
        missing.sort();
        missing.dedup();
        println!("sin mapear: {missing:?}");
    }
}
