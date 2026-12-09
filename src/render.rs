//! Dibujo con Direct2D + DirectWrite. Todas las medidas están en DIP (1/96 de pulgada):
//! Direct2D las escala según los DPI del monitor.
//!
//! La ventana es «layered» con transparencia por píxel: se dibuja en un mapa de bits en memoria
//! (con canal alfa) y se entrega con UpdateLayeredWindow. Así el contorno del marco queda suavizado
//! y lo que está fuera de él es transparente (también para el ratón).

use std::collections::HashMap;

use windows::Win32::Foundation::{COLORREF, D2DERR_RECREATE_TARGET, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{PCWSTR, Result, w};
use windows_numerics::Vector2;

use crate::model::{Player, Race, Region};

pub const WIDTH: f32 = 320.0;
/// Escalón del marco: la pestaña del título sube STEP DIP sobre el resto del borde superior.
const STEP: f32 = 16.0;
/// Fin de la pestaña del título (donde empieza la diagonal).
const TAB_END: f32 = 190.0;
const CHAMFER: f32 = 10.0;
/// Grosor de la barra metálica del borde superior.
const BAR: f32 = 7.0;
const TITLE_H: f32 = 36.0;
const SUB_H: f32 = 16.0;
/// Fila de filtros: región a la izquierda, raza a la derecha.
const FILTER_Y: f32 = TITLE_H + SUB_H + 2.0;
const FILTER_H: f32 = 24.0;
const HEAD_H: f32 = 24.0;
const ROW_H: f32 = 28.0;
const ROWS: usize = 10;
const PAD: f32 = 14.0;
const TABLE_Y: f32 = FILTER_Y + FILTER_H + 8.0;
pub const HEIGHT: f32 = TABLE_Y + HEAD_H + ROW_H * ROWS as f32 + 16.0;
/// Bordes de las columnas: #, Player (raza, nick, bandera), Rating, Last.
/// Player es un 10 % más estrecha que en la primera versión; el espacio pasa a Rating y Last.
const COLS: [f32; 5] = [PAD, PAD + 26.0, WIDTH - PAD - 127.0, WIDTH - PAD - 62.0, WIDTH - PAD];
/// Pestañas de región (rótulos cortos; el nombre completo va en el título).
const REGION_W: [f32; 4] = [52.0, 36.0, 36.0, 36.0];
const REGION_SHORT: [&str; 4] = ["World", "EU", "NA", "SA"];
/// Pestañas de raza: «All» y los tres iconos.
const RACE_TAB_W: f32 = 30.0;
const RACE_X: f32 = WIDTH - PAD - RACE_TAB_W * 4.0;
/// Actualizar y cerrar sobresalen del borde superior, en una carcasa metálica sobre la barra.
/// Separación entre los botones de arriba y el de GitHub: la mitad que en la primera versión (13 → 6,5).
const BUTTONS_Y: (f32, f32) = (9.5, 27.5);
/// Botón de GitHub: al final del subtítulo, bajo el de cerrar.
const GITHUB_Y: (f32, f32) = (TITLE_H - 2.0, TITLE_H + 15.0);
pub const GITHUB_URL: &str = "https://github.com/cketiel/top10-BSL";
pub const RANKING_URL: &str = "https://bombasticstarleague.com/rankings";
const GITHUB_MARK: &[u8] = include_bytes!("../assets/github-mark.png");
const DEVELOPED_BY: &str = "Developed by Roger Rodríguez Navarro (cketiel)";
const FULL_RANKING: &str = "View full ranking";
/// Parte del título que enlaza con el ranking completo.
const LINK_TEXT: &str = "BSL";
const REFRESH: (f32, f32) = (WIDTH - 64.0, WIDTH - 40.0);
const CLOSE: (f32, f32) = (WIDTH - 37.0, WIDTH - 13.0);
const GITHUB: (f32, f32) = CLOSE;
/// Ancho de «BSL» en el título (Bahnschrift 16): fijo, para el hit-test sin medir texto.
const LINK_W: f32 = 30.0;
const RACE_W: f32 = 17.0;
const RACE_H: f32 = 15.0;

// Paleta de los menús de StarCraft: Remastered (marco oxidado, líneas rojas, títulos lavanda, textos verdes).
const BG_TOP: u32 = 0x232528;
const BG_BOTTOM: u32 = 0x0E0F11;
const EDGE: u32 = 0x2B2018;
const EDGE_LIGHT: u32 = 0x5A4532;
const METAL_DARK: u32 = 0x18120B;
const METAL: u32 = 0x6A5536;
const METAL_LIGHT: u32 = 0xB0956A;
const RED_LINE: u32 = 0xA01E14;
const HAZARD: u32 = 0xD1A72A;
const LED: u32 = 0x45D24A;
const LAVENDER: u32 = 0xC9CBF2;
const HEAD_FG: u32 = 0x9EA0DC;
const GREEN: u32 = 0xA6EC62;
const GREEN_DIM: u32 = 0x6E9E46;
const MUTED: u32 = 0xB5B5B5;
const SOFT: u32 = 0x8A8A8A;
const RATING: u32 = 0xF2D36B;
const SUCCESS: u32 = 0x5BE36A;
const DANGER: u32 = 0xF2554A;
const ROW_LINE: u32 = 0x2C2C2E;

/// Iconos de raza de la web (PNG de 17×15 px, ~1 KB en total) dentro del ejecutable.
const RACE_ICONS: [(Race, &[u8]); 4] = [
    (Race::Protoss, include_bytes!("../assets/race-protoss.png")),
    (Race::Terran, include_bytes!("../assets/race-terran.png")),
    (Race::Zerg, include_bytes!("../assets/race-zerg.png")),
    (Race::Random, include_bytes!("../assets/race-random.png")),
];

/// Contorno del widget, en el sentido de las agujas del reloj: pestaña del título arriba a la
/// izquierda y bajada en diagonal, como los paneles del menú del juego.
fn outline() -> Vec<(f32, f32)> {
    let (w, h, c) = (WIDTH, HEIGHT, CHAMFER);
    vec![
        (0.0, c),
        (c, 0.0),
        (TAB_END, 0.0),
        (TAB_END + STEP, STEP),
        (w - c, STEP),
        (w, STEP + c),
        (w, h - 16.0),
        (w - 16.0, h),
        (16.0, h),
        (0.0, h - 16.0),
    ]
}

/// El mismo contorno desplazado `d` DIP hacia dentro (cada vértice, en la intersección de los
/// dos lados desplazados).
fn inset(pts: &[(f32, f32)], d: f32) -> Vec<(f32, f32)> {
    let n = pts.len();
    let normal = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        (-dy / len, dx / len)
    };
    (0..n)
        .map(|i| {
            let (prev, cur, next) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (n1, n2) = (normal(prev, cur), normal(cur, next));
            let k = d / (1.0 + n1.0 * n2.0 + n1.1 * n2.1);
            (cur.0 + (n1.0 + n2.0) * k, cur.1 + (n1.1 + n2.1) * k)
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Refresh,
    Close,
    Region(Region),
    /// None = todas las razas.
    Race(Option<Race>),
    /// Botón de GitHub: abre el repositorio.
    Github,
    /// «BSL» del título: abre el ranking completo en la web.
    Link,
    Body,
}

fn region_tab(region: Region) -> (f32, f32) {
    let left = PAD + REGION_W[..region.index()].iter().sum::<f32>();
    (left, left + REGION_W[region.index()])
}

/// Pestañas de raza: 0 = All, 1..=3 = P, T, Z.
fn race_tab(i: usize) -> (f32, f32) {
    let left = RACE_X + RACE_TAB_W * i as f32;
    (left, left + RACE_TAB_W)
}

/// Columnas del botón que corresponde a un Hit (solo Refresh y Close).
fn hit_span(hit: Hit) -> Option<(f32, f32)> {
    match hit {
        Hit::Refresh => Some(REFRESH),
        Hit::Close => Some(CLOSE),
        Hit::Github => Some(GITHUB),
        _ => None,
    }
}

const RACE_FILTERS: [Option<Race>; 4] = [None, Some(Race::Protoss), Some(Race::Terran), Some(Race::Zerg)];

pub fn hit_test(x: f32, y: f32) -> Hit {
    let in_buttons = y >= BUTTONS_Y.0 - 2.0 && y < BUTTONS_Y.1 + 2.0;
    if in_buttons && x >= REFRESH.0 && x < REFRESH.1 {
        return Hit::Refresh;
    }
    if y >= GITHUB_Y.0 && y < GITHUB_Y.1 && x >= GITHUB.0 && x < GITHUB.1 {
        return Hit::Github;
    }
    if y >= BAR + 4.0 && y < TITLE_H - 2.0 && x >= 16.0 && x < 18.0 + LINK_W {
        return Hit::Link;
    }
    if in_buttons && x >= CLOSE.0 && x < CLOSE.1 {
        return Hit::Close;
    }
    if y >= FILTER_Y && y < FILTER_Y + FILTER_H {
        for region in Region::ALL {
            let (left, right) = region_tab(region);
            if x >= left && x < right {
                return Hit::Region(region);
            }
        }
        for (i, race) in RACE_FILTERS.iter().enumerate() {
            let (left, right) = race_tab(i);
            if x >= left && x < right {
                return Hit::Race(*race);
            }
        }
    }
    Hit::Body
}

pub struct View<'a> {
    pub title: String,
    pub subtitle: String,
    pub alert: bool,
    pub busy: bool,
    pub region: Region,
    pub race: Option<Race>,
    pub players: &'a [Player],
    /// Botón bajo el ratón (Refresh o Close), para resaltarlo y mostrar su tooltip.
    pub hover: Option<Hit>,
    /// Texto del tooltip del botón de actualizar (cambia mientras descarga o en espera).
    pub refresh_tip: &'a str,
}

struct Formats {
    title: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    small: IDWriteTextFormat,
    tab: IDWriteTextFormat,
    tab_bold: IDWriteTextFormat,
    head_left: IDWriteTextFormat,
    head: IDWriteTextFormat,
    rank: IDWriteTextFormat,
    name: IDWriteTextFormat,
    center: IDWriteTextFormat,
    center_bold: IDWriteTextFormat,
    tiny: IDWriteTextFormat,
    tip: IDWriteTextFormat,
}

/// Mapa de bits en memoria (32 bits con alfa) donde se dibuja la ventana.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    width: i32,
    height: i32,
}

impl Surface {
    fn new(width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, old, width, height })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Renderer {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    wic: IWICImagingFactory,
    formats: Formats,
    target: Option<(ID2D1DCRenderTarget, ID2D1SolidColorBrush)>,
    surface: Option<Surface>,
    /// Banderas ya decodificadas (None = archivo ilegible).
    flags: HashMap<String, Option<ID2D1Bitmap>>,
    races: HashMap<Race, Option<ID2D1Bitmap>>,
    github: Option<Option<ID2D1Bitmap>>,
    dpi: f32,
}

fn rgb(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 0xFF) as f32 / 255.0,
        g: ((c >> 8) & 0xFF) as f32 / 255.0,
        b: (c & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

fn rgba(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a, ..rgb(c) }
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

fn text_format(
    dw: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    bold: bool,
    align: DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let format = dw.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetTextAlignment(align)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(format)
    }
}

impl Renderer {
    pub fn new(dpi: f32) -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let ui = w!("Segoe UI");
            // Bahnschrift (de Windows) es lo más parecido a la tipografía cuadrada de los menús del juego.
            let sc = w!("Bahnschrift");
            let (lead, center) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER);
            let formats = Formats {
                title: text_format(&dw, sc, 16.0, false, lead)?,
                icon: text_format(&dw, w!("Segoe MDL2 Assets"), 10.5, false, center)?,
                small: text_format(&dw, ui, 10.5, false, lead)?,
                tab: text_format(&dw, sc, 12.0, false, center)?,
                tab_bold: text_format(&dw, sc, 12.0, true, center)?,
                head_left: text_format(&dw, sc, 11.0, false, lead)?,
                head: text_format(&dw, sc, 11.0, false, center)?,
                rank: text_format(&dw, ui, 12.5, true, lead)?,
                name: text_format(&dw, w!("Segoe UI Semibold"), 12.5, false, lead)?,
                center: text_format(&dw, ui, 12.5, false, center)?,
                center_bold: text_format(&dw, ui, 12.5, true, center)?,
                tiny: text_format(&dw, ui, 7.5, true, center)?,
                tip: text_format(&dw, sc, 11.5, false, lead)?,
            };
            Ok(Self {
                d2d,
                dw,
                wic,
                formats,
                target: None,
                surface: None,
                flags: HashMap::new(),
                races: HashMap::new(),
                github: None,
                dpi,
            })
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        if let Some((target, _)) = &self.target {
            unsafe { target.SetDpi(dpi, dpi) };
        }
    }

    /// El mapa de bits se rehace con el tamaño nuevo en el próximo dibujo.
    pub fn resize(&mut self, _width: u32, _height: u32) {
        self.surface = None;
    }

    /// Olvida las imágenes que no se pudieron cargar, para reintentarlo tras una descarga.
    pub fn forget_missing_images(&mut self) {
        self.flags.retain(|_, bitmap| bitmap.is_some());
    }

    fn ensure_target(&mut self) -> Result<(ID2D1DCRenderTarget, ID2D1SolidColorBrush)> {
        if let Some(pair) = &self.target {
            return Ok(pair.clone());
        }
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                // Por software: con la GPU el driver gráfico sumaba ~37 MB de RAM para una tabla estática.
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let target = self.d2d.CreateDCRenderTarget(&props)?;
            let brush = target.CreateSolidColorBrush(&rgb(0), None)?;
            self.target = Some((target.clone(), brush.clone()));
            Ok((target, brush))
        }
    }

    /// Decodifica una imagen PNG desde memoria (desde archivo quedaba bloqueado).
    fn decode(&self, target: &ID2D1RenderTarget, bytes: &[u8]) -> Option<ID2D1Bitmap> {
        unsafe {
            (|| -> Result<ID2D1Bitmap> {
                let stream = self.wic.CreateStream()?;
                stream.InitializeFromMemory(bytes)?;
                let decoder = self.wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?;
                let frame = decoder.GetFrame(0)?;
                let converter = self.wic.CreateFormatConverter()?;
                converter.Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )?;
                target.CreateBitmapFromWicBitmap(&converter, None)
            })()
            .ok()
        }
    }

    fn flag(&mut self, target: &ID2D1RenderTarget, code: &str) -> Option<ID2D1Bitmap> {
        if let Some(bitmap) = self.flags.get(code) {
            return bitmap.clone();
        }
        let path = crate::store::flag_path(code)?;
        let bytes = std::fs::read(path).ok()?; // Aún no descargada: se reintentará en el próximo dibujo.
        let bitmap = self.decode(target, &bytes);
        self.flags.insert(code.to_string(), bitmap.clone());
        bitmap
    }

    fn race(&mut self, target: &ID2D1RenderTarget, race: Race) -> Option<ID2D1Bitmap> {
        if let Some(bitmap) = self.races.get(&race) {
            return bitmap.clone();
        }
        let bytes = RACE_ICONS.iter().find(|(r, _)| *r == race)?.1;
        let bitmap = self.decode(target, bytes);
        self.races.insert(race, bitmap.clone());
        bitmap
    }

    /// Ancho en DIP de un texto con un formato (para colocar la bandera justo tras el nick).
    fn text_width(&self, format: &IDWriteTextFormat, s: &str, max: f32) -> f32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            self.dw
                .CreateTextLayout(&wide, format, max, ROW_H)
                .and_then(|layout| {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    layout.GetMetrics(&mut m).map(|_| m.width.min(max))
                })
                .unwrap_or(max)
        }
    }

    pub fn draw(&mut self, hwnd: HWND, view: &View) {
        let Ok((dc_target, brush)) = self.ensure_target() else { return };
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let (pw, ph) = (rc.right - rc.left, rc.bottom - rc.top);
        if pw <= 0 || ph <= 0 {
            return;
        }
        if self.surface.as_ref().is_none_or(|s| s.width != pw || s.height != ph) {
            self.surface = Surface::new(pw, ph);
        }
        let Some(dc) = self.surface.as_ref().map(|s| s.dc) else { return };
        if unsafe { dc_target.BindDC(dc, &rc) }.is_err() {
            return;
        }
        let target: ID2D1RenderTarget = (*dc_target).clone();

        let rows: Vec<&Player> = view.players.iter().take(ROWS).collect();
        let flags: Vec<Option<ID2D1Bitmap>> = rows.iter().map(|p| self.flag(&target, &p.flag)).collect();
        let races: Vec<Option<ID2D1Bitmap>> = rows.iter().map(|p| self.race(&target, p.race)).collect();
        let race_icons: Vec<Option<ID2D1Bitmap>> = Race::PLAYABLE.iter().map(|&r| self.race(&target, r)).collect();
        let name_x = COLS[1] + RACE_W + 7.0;
        let name_max = COLS[2] - name_x - 26.0;
        let widths: Vec<f32> = rows.iter().map(|p| self.text_width(&self.formats.name, &p.name, name_max)).collect();
        let title_w = self.text_width(&self.formats.title, &view.title, TAB_END - 40.0);
        if self.github.is_none() {
            self.github = Some(self.decode(&target, GITHUB_MARK));
        }
        let github = self.github.clone().flatten();
        let bsl_w = self.text_width(&self.formats.title, LINK_TEXT, 100.0);
        let tip_w = |s: &str| self.text_width(&self.formats.tip, s, 300.0) + 16.0;
        let tip_widths = [
            (view.refresh_tip, tip_w(view.refresh_tip)),
            ("Close", tip_w("Close")),
            (DEVELOPED_BY, tip_w(DEVELOPED_BY)),
            (FULL_RANKING, tip_w(FULL_RANKING)),
        ];
        let self_tip_width = |s: &str| tip_widths.iter().find(|(t, _)| *t == s).map_or(80.0, |(_, w)| *w);
        let f = &self.formats;
        let t = &target;
        let d2d = &self.d2d;

        let fill = |r: D2D_RECT_F, c: D2D1_COLOR_F| unsafe {
            brush.SetColor(&c);
            t.FillRectangle(&r, &brush);
        };
        let text = |format: &IDWriteTextFormat, s: &str, r: D2D_RECT_F, c: u32| unsafe {
            brush.SetColor(&rgb(c));
            let wide: Vec<u16> = s.encode_utf16().collect();
            t.DrawText(&wide, format, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        };
        let line = |x0: f32, y0: f32, x1: f32, y1: f32, c: D2D1_COLOR_F| unsafe {
            brush.SetColor(&c);
            t.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, &brush, 1.0, None);
        };
        let bitmap = |b: &Option<ID2D1Bitmap>, r: D2D_RECT_F, opacity: f32| unsafe {
            if let Some(b) = b {
                t.DrawBitmap(b, Some(&r), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
        };
        // Polígono (cerrado o abierto) como geometría de Direct2D.
        let path = |pts: &[(f32, f32)], closed: bool| -> Option<ID2D1PathGeometry> {
            unsafe {
                let g = d2d.CreatePathGeometry().ok()?;
                let sink = g.Open().ok()?;
                let begin = if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
                sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, begin);
                let rest: Vec<Vector2> = pts[1..].iter().map(|p| Vector2 { X: p.0, Y: p.1 }).collect();
                sink.AddLines(&rest);
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close().ok()?;
                Some(g)
            }
        };
        let stroke = |g: &Option<ID2D1PathGeometry>, c: D2D1_COLOR_F, width: f32| unsafe {
            if let Some(g) = g {
                brush.SetColor(&c);
                t.DrawGeometry(g, &brush, width, None);
            }
        };
        let fill_path = |g: &Option<ID2D1PathGeometry>, c: D2D1_COLOR_F| unsafe {
            if let Some(g) = g {
                brush.SetColor(&c);
                t.FillGeometry(g, &brush, None);
            }
        };
        let gradient = |stops: &[(f32, D2D1_COLOR_F)], y0: f32, y1: f32| -> Option<ID2D1LinearGradientBrush> {
            unsafe {
                let stops: Vec<D2D1_GRADIENT_STOP> =
                    stops.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color }).collect();
                let coll = t.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 0.0, Y: y0 },
                    endPoint: Vector2 { X: 0.0, Y: y1 },
                };
                t.CreateLinearGradientBrush(&props, None, &coll).ok()
            }
        };
        // Caja hundida de los filtros: fondo oscuro con borde marrón, como los marcos de las listas del juego.
        let well = |r: D2D_RECT_F| {
            fill(r, rgba(0x000000, 0.45));
            line(r.left, r.top + 0.5, r.right, r.top + 0.5, rgba(0x000000, 0.8));
            unsafe {
                brush.SetColor(&rgb(EDGE_LIGHT));
                t.DrawRectangle(&r, &brush, 1.0, None);
            }
        };
        // Botón activo, como «Ok» y «Cancel»: caja oscura con línea roja y un brillo arriba.
        let red_button = |r: D2D_RECT_F| unsafe {
            if let Some(b) = gradient(&[(0.0, rgb(0x2A2A2C)), (1.0, rgb(0x0B0B0C))], r.top, r.bottom) {
                t.FillRectangle(&r, &b);
            }
            brush.SetColor(&rgb(RED_LINE));
            t.DrawRectangle(&r, &brush, 1.0, None);
            fill(rect(r.left + 1.0, r.top + 1.0, r.right - 1.0, r.top + 2.0), rgba(0xFFFFFF, 0.10));
        };

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&rgba(0, 0.0)));
        }

        // Fondo del panel.
        let shape = outline();
        if let (Some(g), Some(b)) = (path(&shape, true), gradient(&[(0.0, rgb(BG_TOP)), (1.0, rgb(BG_BOTTOM))], 0.0, HEIGHT)) {
            unsafe { target.FillGeometry(&g, &b, None) };
        }

        // Título (con el icono de la raza filtrada) y subtítulo.
        // «BSL» es un enlace al ranking completo: verde como los textos pulsables del juego.
        let link_hot = view.hover == Some(Hit::Link);
        let rest = view.title.strip_prefix(LINK_TEXT).unwrap_or(&view.title);
        text(&f.title, LINK_TEXT, rect(18.0, BAR + 2.0, 18.0 + bsl_w + 1.0, TITLE_H), if link_hot { 0xE8FFD0 } else { GREEN });
        text(&f.title, rest, rect(18.0 + bsl_w, BAR + 2.0, TAB_END - 4.0, TITLE_H), LAVENDER);
        if link_hot {
            line(18.0, TITLE_H - 5.5, 18.0 + bsl_w, TITLE_H - 5.5, rgba(0xE8FFD0, 0.85));
        }
        if let Some(race) = view.race {
            let x = 18.0 + title_w + 7.0;
            let cy = (BAR + 2.0 + TITLE_H) / 2.0 + 0.5;
            let i = Race::PLAYABLE.iter().position(|&r| r == race).unwrap_or(0);
            bitmap(&race_icons[i], rect(x, cy - RACE_H / 2.0, x + RACE_W, cy + RACE_H / 2.0), 1.0);
        }
        let sub_c = if view.alert { DANGER } else { SOFT };
        text(&f.small, &view.subtitle, rect(18.0, TITLE_H - 3.0, GITHUB.0 - 6.0, FILTER_Y - 1.0), sub_c);

        // Filtros: región y raza, cada uno en su caja hundida.
        let fy = (FILTER_Y, FILTER_Y + FILTER_H);
        well(rect(PAD + 0.5, fy.0 + 0.5, region_tab(Region::SouthAmerica).1 - 0.5, fy.1 - 0.5));
        well(rect(RACE_X + 0.5, fy.0 + 0.5, race_tab(3).1 - 0.5, fy.1 - 0.5));
        for region in Region::ALL {
            let (left, right) = region_tab(region);
            let r = rect(left + 2.5, fy.0 + 2.5, right - 2.5, fy.1 - 2.5);
            let label = REGION_SHORT[region.index()];
            if region == view.region {
                red_button(r);
                text(&f.tab_bold, label, r, GREEN);
            } else {
                text(&f.tab, label, r, GREEN_DIM);
            }
        }
        for (i, race) in RACE_FILTERS.iter().enumerate() {
            let (left, right) = race_tab(i);
            let r = rect(left + 2.5, fy.0 + 2.5, right - 2.5, fy.1 - 2.5);
            let active = *race == view.race;
            if active {
                red_button(r);
            }
            if i == 0 {
                text(if active { &f.tab_bold } else { &f.tab }, "All", r, if active { GREEN } else { GREEN_DIM });
            } else {
                let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                let icon = rect(cx - RACE_W / 2.0, cy - RACE_H / 2.0, cx + RACE_W / 2.0, cy + RACE_H / 2.0);
                bitmap(&race_icons[i - 1], icon, if active { 1.0 } else { 0.8 });
            }
        }

        // Panel de la tabla: caja oscura con línea roja, cabecera con banda negra.
        let panel = rect(PAD - 2.5, TABLE_Y + 0.5, WIDTH - PAD + 2.5, HEIGHT - 14.5);
        fill(panel, rgba(0x000000, 0.35));
        let head = rect(0.0, TABLE_Y, 0.0, TABLE_Y + HEAD_H);
        fill(rect(panel.left, panel.top, panel.right, head.bottom), rgba(0x000000, 0.45));
        unsafe {
            brush.SetColor(&rgb(RED_LINE));
            target.DrawRectangle(&panel, &brush, 1.0, None);
        }
        let col = |i: usize, r: D2D_RECT_F| rect(COLS[i], r.top, COLS[i + 1], r.bottom);
        text(&f.head_left, "#", rect(COLS[0] + 6.0, head.top, COLS[1], head.bottom), HEAD_FG);
        text(&f.head_left, "PLAYER", rect(COLS[1], head.top, COLS[2], head.bottom), HEAD_FG);
        text(&f.head, "RATING", col(2, head), HEAD_FG);
        text(&f.head, "LAST", col(3, head), HEAD_FG);
        line(panel.left + 1.0, head.bottom - 0.5, panel.right - 1.0, head.bottom - 0.5, rgba(RED_LINE, 0.7));

        let body_y = TABLE_Y + HEAD_H;
        if rows.is_empty() && view.race.is_some() {
            text(&f.center, "No players", rect(panel.left, body_y, panel.right, body_y + ROW_H * 2.0), SOFT);
        }
        for (row, player) in rows.iter().enumerate() {
            let y = body_y + row as f32 * ROW_H;
            let bottom = y + ROW_H;
            let cy = y + ROW_H / 2.0;
            if row + 1 < ROWS {
                line(panel.left + 6.0, bottom - 0.5, panel.right - 6.0, bottom - 0.5, rgb(ROW_LINE));
            }
            text(&f.rank, &(row + 1).to_string(), rect(COLS[0] + 6.0, y, COLS[1], bottom), MUTED);
            bitmap(&races[row], rect(COLS[1], cy - RACE_H / 2.0, COLS[1] + RACE_W, cy + RACE_H / 2.0), 1.0);
            text(&f.name, &player.name, rect(name_x, y, name_x + name_max, bottom), GREEN);

            if !player.flag.is_empty() {
                let fx = name_x + widths[row] + 7.0;
                let flag_rect = rect(fx, cy - 6.0, fx + 16.0, cy + 6.0);
                match &flags[row] {
                    Some(_) => bitmap(&flags[row], flag_rect, 1.0),
                    None => text(&f.tiny, &player.flag.to_uppercase(), flag_rect, SOFT),
                }
            }

            let r = rect(0.0, y, 0.0, bottom);
            text(&f.center_bold, &format!("{:.0}", player.rating), col(2, r), RATING);
            let (last, color) = match player.last_change {
                Some(c) if c > 0.0 => (format!("▲ {:.1}", c), SUCCESS),
                Some(c) if c < 0.0 => (format!("▼ {:.1}", -c), DANGER),
                Some(c) => (format!("– {:.1}", c.abs()), SOFT),
                None => ("–".to_string(), SOFT),
            };
            text(&f.center, &last, col(3, r), color);
        }

        // Bordes rectos como los paneles del juego: banda marrón oscura por fuera y línea roja por dentro.
        stroke(&path(&inset(&shape, 1.75), true), rgb(EDGE), 3.5);
        stroke(&path(&inset(&shape, 0.5), true), rgba(EDGE_LIGHT, 0.9), 1.0);
        stroke(&path(&inset(&shape, 4.0), true), rgba(RED_LINE, 0.95), 1.0);

        // Barra metálica oxidada por el borde superior (pestaña, diagonal y tramo derecho).
        let top: Vec<(f32, f32)> = inset(&shape, BAR / 2.0)[..6].to_vec();
        let bar = path(&top, false);
        stroke(&bar, rgb(METAL_DARK), BAR + 2.0);
        if let (Some(g), Some(b)) = (
            &bar,
            gradient(&[(0.0, rgb(METAL_LIGHT)), (0.45, rgb(METAL)), (1.0, rgb(0x3A2C1C))], 0.0, STEP + BAR),
        ) {
            unsafe { target.DrawGeometry(g, &b, BAR, None) };
        }
        // Franja de peligro amarilla y negra en la pestaña.
        unsafe {
            let band = rect(26.0, 1.5, TAB_END - 14.0, BAR - 1.5);
            fill(band, rgb(METAL_DARK));
            target.PushAxisAlignedClip(&band, D2D1_ANTIALIAS_MODE_ALIASED);
            let mut x = band.left - 6.0;
            while x < band.right {
                fill_path(
                    &path(&[(x, band.bottom), (x + 4.0, band.top), (x + 8.0, band.top), (x + 4.0, band.bottom)], true),
                    rgb(HAZARD),
                );
                x += 8.0;
            }
            target.PopAxisAlignedClip();
        }
        // Remaches y piloto verde del marco.
        for x in [14.0, TAB_END - 6.0] {
            unsafe {
                let e = D2D1_ELLIPSE { point: Vector2 { X: x, Y: BAR / 2.0 }, radiusX: 1.5, radiusY: 1.5 };
                brush.SetColor(&rgb(0xD9C49A));
                target.FillEllipse(&e, &brush);
            }
        }
        let led = rect(TAB_END + STEP + 10.0, STEP - 0.5, TAB_END + STEP + 32.0, STEP + BAR + 0.5);
        unsafe {
            let rr = D2D1_ROUNDED_RECT { rect: led, radiusX: 1.5, radiusY: 1.5 };
            brush.SetColor(&rgb(METAL_DARK));
            target.FillRoundedRectangle(&rr, &brush);
            brush.SetColor(&rgb(METAL_LIGHT));
            target.DrawRoundedRectangle(&rr, &brush, 0.8, None);
        }
        fill(rect(led.left + 2.5, led.top + 2.0, led.left + 11.5, led.bottom - 2.0), rgb(LED));
        for i in 0..2 {
            let x = led.left + 14.0 + i as f32 * 3.5;
            fill(rect(x, led.top + 3.0, x + 2.0, led.top + 5.0), rgb(0xD03A2A));
        }

        // Actualizar y cerrar: carcasa metálica que sobresale del borde superior y se apoya en la barra,
        // con los dos botones como «Ok»/«Cancel» dentro.
        let by1 = BUTTONS_Y.1;
        let (hl, hr) = (REFRESH.0 - 5.0, CLOSE.1 + 5.0);
        let (ht, hb) = (BUTTONS_Y.0 - 3.0, (BUTTONS_Y.1 + 3.0).max(STEP + BAR));
        let housing = [(hl, hb), (hl, ht + 4.0), (hl + 4.0, ht), (hr - 4.0, ht), (hr, ht + 4.0), (hr, hb)];
        let hg = path(&housing, true);
        stroke(&hg, rgb(METAL_DARK), 2.0);
        if let (Some(g), Some(b)) =
            (&hg, gradient(&[(0.0, rgb(METAL_LIGHT)), (0.35, rgb(METAL)), (1.0, rgb(0x3A2C1C))], ht, hb))
        {
            unsafe { target.FillGeometry(g, &b, None) };
        }
        stroke(&path(&inset(&housing, 1.2), true), rgba(0xFFFFFF, 0.12), 0.8);
        // Franja de peligro bajo los botones, sobre la barra.
        unsafe {
            let band = rect(hl + 3.0, by1 + 1.5, hr - 3.0, hb - 1.5);
            fill(band, rgb(METAL_DARK));
            target.PushAxisAlignedClip(&band, D2D1_ANTIALIAS_MODE_ALIASED);
            let mut x = band.left - 6.0;
            while x < band.right {
                fill_path(
                    &path(&[(x, band.bottom), (x + 3.0, band.top), (x + 6.0, band.top), (x + 3.0, band.bottom)], true),
                    rgb(HAZARD),
                );
                x += 6.0;
            }
            target.PopAxisAlignedClip();
        }
        let gy = GITHUB_Y;
        for (span, glyph, color, y) in [
            (REFRESH, "\u{E72C}", if view.busy { SOFT } else { GREEN }, BUTTONS_Y),
            (CLOSE, "\u{E711}", GREEN, BUTTONS_Y),
            (GITHUB, "", GREEN, gy),
        ] {
            let (by0, by1) = y;
            let r = rect(span.0 + 0.5, by0 + 0.5, span.1 - 0.5, by1 - 0.5);
            let hot = view.hover.is_some_and(|h| hit_span(h) == Some(span));
            red_button(r);
            if hot {
                // Resaltado: fondo verdoso, borde rojo vivo con halo y el icono casi blanco.
                if let Some(b) = gradient(&[(0.0, rgba(0x3E6B2A, 0.55)), (1.0, rgba(0x14240E, 0.55))], r.top, r.bottom) {
                    unsafe { target.FillRectangle(&r, &b) };
                }
                unsafe {
                    brush.SetColor(&rgba(0xFF3B2A, 0.35));
                    target.DrawRectangle(&rect(r.left - 1.0, r.top - 1.0, r.right + 1.0, r.bottom + 1.0), &brush, 1.0, None);
                    brush.SetColor(&rgb(0xFF4A35));
                    target.DrawRectangle(&r, &brush, 1.0, None);
                }
            }
            if glyph.is_empty() {
                let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                bitmap(&github, rect(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0), if hot { 1.0 } else { 0.7 });
            } else {
                text(&f.icon, glyph, r, if hot { 0xE8FFD0 } else { color });
            }
        }

        // Tooltip al estilo de StarCraft: caja negra translúcida con borde gris azulado y texto claro.
        if let Some(h) = view.hover {
            // (texto, borde derecho, arriba); el de «BSL» se alinea por la izquierda.
            let tip = match h {
                Hit::Refresh => Some((view.refresh_tip, REFRESH.1 + 4.0, BUTTONS_Y.1 + 9.0)),
                Hit::Close => Some(("Close", CLOSE.1 + 4.0, BUTTONS_Y.1 + 9.0)),
                Hit::Github => Some((DEVELOPED_BY, GITHUB.1 + 4.0, GITHUB_Y.1 + 4.0)),
                Hit::Link => Some((FULL_RANKING, 14.0 + self_tip_width(FULL_RANKING), TITLE_H - 1.0)),
                _ => None,
            };
            if let Some((tip, right, top)) = tip {
                let w = self_tip_width(tip);
                let right = right.min(WIDTH - 8.0);
                let r = rect(right - w, top, right, top + 18.0);
                fill(r, rgba(0x000000, 0.88));
                unsafe {
                    brush.SetColor(&rgb(0x7C8AA8));
                    target.DrawRectangle(&rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), &brush, 1.0, None);
                }
                line(r.left + 2.0, r.top + 2.0, r.right - 2.0, r.top + 2.0, rgba(0xFFFFFF, 0.08));
                text(&f.tip, tip, rect(r.left + 8.0, r.top, r.right - 6.0, r.bottom), 0xE6E6F0);
            }
        }

        let ok = unsafe { target.EndDraw(None, None) };
        if let Err(e) = ok {
            if e.code() == D2DERR_RECREATE_TARGET {
                self.target = None;
                self.flags.clear();
                self.races.clear();
                self.github = None;
            }
            return;
        }
        // Entrega el mapa de bits (con su alfa) a la ventana.
        unsafe {
            let size = SIZE { cx: pw, cy: ph };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                None,
                Some(&size),
                Some(dc),
                Some(&origin),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}
