//! Truco 3: un WebView2 oculto (el motor de Edge que trae Windows 11). Es un navegador real (pasa
//! cualquier filtro anti-bots), pero arranca procesos de Edge (~100 MB durante unos segundos): solo se usa
//! si fallan la vía simple, `curl.exe` y PowerShell. Se ejecuta en el hilo de descarga, con su propio bucle de mensajes.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationCompletedEventHandler, WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use crate::store;

const TIMEOUT: Duration = Duration::from_secs(45);
/// Archivo ligero (21 bytes) de la web; `robots.txt` da 403. Basta para que los `fetch` del script vayan como desde la web.
const START_URL: &str = "https://bombasticstarleague.com/version.json";

fn script() -> String {
    format!(
        r#"(async () => {{
  try {{
    const r = await fetch({url:?});
    if (!r.ok) throw new Error('HTTP ' + r.status);
    chrome.webview.postMessage(JSON.stringify({{ players: await r.json() }}));
  }} catch (e) {{
    chrome.webview.postMessage(JSON.stringify({{ error: String(e) }}));
  }}
}})();"#,
        url = crate::sources::API_URL
    )
}

/// Devuelve el JSON de la API tal cual (la lista de jugadores).
pub fn fetch() -> Result<String, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hwnd = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .map_err(|e| e.to_string())?;
        let result = run(hwnd);
        let _ = DestroyWindow(hwnd);
        result
    }
}

fn run(hwnd: HWND) -> Result<String, String> {
    let err = |e: webview2_com::Error| format!("{e:?}");
    unsafe {
        let folder = HSTRING::from(store::webview_dir().as_os_str());
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |result, environment| {
                result?;
                tx.send(environment).map_err(|_| windows::core::Error::from(E_FAIL))
            }),
        )
        .map_err(err)?;
        let environment = rx.recv().ok().flatten().ok_or("WebView2 no disponible")?;

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                environment.CreateCoreWebView2Controller(hwnd, &handler).map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |result, controller| {
                result?;
                tx.send(controller).map_err(|_| windows::core::Error::from(E_FAIL))
            }),
        )
        .map_err(err)?;
        let controller = rx.recv().ok().flatten().ok_or("sin controlador de WebView2")?;
        let result = navigate_and_wait(&controller);
        let _ = controller.Close();
        result
    }
}

unsafe fn navigate_and_wait(controller: &ICoreWebView2Controller) -> Result<String, String> {
    unsafe {
        let webview = controller.CoreWebView2().map_err(|e| e.to_string())?;
        let (tx, rx) = mpsc::channel::<String>();

        let mut token = Default::default();
        let tx_message = tx.clone();
        webview
            .add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut message = PWSTR::null();
                        args.TryGetWebMessageAsString(&mut message)?;
                        let _ = tx_message.send(take_pwstr(message));
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| e.to_string())?;

        let script = HSTRING::from(script());
        let page = webview.clone();
        webview
            .add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    let mut ok = BOOL::default();
                    if let Some(args) = args {
                        args.IsSuccess(&mut ok)?;
                    }
                    if ok.as_bool() {
                        page.ExecuteScript(&script, None)?;
                    } else {
                        let _ = tx.send(r#"{"error":"no se pudo cargar la web de la BSL"}"#.to_string());
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| e.to_string())?;

        webview.Navigate(&HSTRING::from(START_URL)).map_err(|e| e.to_string())?;
        let message = pump_until(&rx, TIMEOUT)?;

        let mut value: Value = serde_json::from_str(&message).map_err(|e| e.to_string())?;
        if let Some(error) = value["error"].as_str() {
            return Err(error.to_string());
        }
        Ok(value["players"].take().to_string())
    }
}

/// Bombea mensajes del hilo hasta recibir el resultado o agotar el tiempo.
fn pump_until(rx: &mpsc::Receiver<String>, timeout: Duration) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    unsafe {
        // Temporizador del hilo: despierta GetMessage aunque no llegue nada más.
        let timer = SetTimer(None, 0, 250, None);
        let mut msg = MSG::default();
        let result = loop {
            if let Ok(message) = rx.try_recv() {
                break Ok(message);
            }
            if Instant::now() >= deadline {
                break Err("tiempo agotado".to_string());
            }
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break Err("bucle de mensajes cerrado".to_string());
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        };
        let _ = KillTimer(None, timer);
        result
    }
}
