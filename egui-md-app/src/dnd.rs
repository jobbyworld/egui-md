//! Le glisser-déposer sous Wayland, que winit 0.30 ne gère pas (il ne le fait qu'en X11, et seulement pour des
//! fichiers locaux). On écoute le `wl_data_device` du siège sur la connexion Wayland de la fenêtre, dans un fil
//! à part, et on transmet à l'application ce qui est déposé : des fichiers (gestionnaire de fichiers), une image
//! (ses octets, quand le navigateur les fournit) ou des adresses web (une image glissée depuis une page).

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use eframe::egui;
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};

const URI_LIST: &str = "text/uri-list";

/// `EGUI_MD_DND_DEBUG=1` : ce que le compositeur envoie, sur la sortie d'erreur.
fn debug(msg: impl FnOnce() -> String) {
    if std::env::var_os("EGUI_MD_DND_DEBUG").is_some() {
        eprintln!("[dnd] {}", msg());
    }
}

/// Ce qu'un dépôt apporte à l'application.
pub enum Dropped {
    /// des données survolent la fenêtre (`true`) ou la quittent (`false`)
    Hover(bool),
    Files(Vec<PathBuf>),
    /// une image déposée telle quelle : son nom s'il est connu, son extension (`png`, `jpg`…) et ses octets
    Image { stem: String, ext: String, bytes: Vec<u8> },
    /// du texte glissé (une sélection d'une autre application)
    Text(String),
    /// des adresses web (une image glissée depuis un navigateur qui ne fournit que son URL)
    Urls(Vec<String>),
}

/// L'écoute en cours ; s'arrête avec [`Dnd::stop`] (avant que winit ne ferme la connexion).
pub struct Dnd {
    pub rx: Receiver<Dropped>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Dnd {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct State {
    /// les types MIME annoncés par chaque offre
    mimes: HashMap<ObjectId, Vec<String>>,
    /// l'offre qui survole la fenêtre, et ses types
    current: Option<(WlDataOffer, Vec<String>)>,
    conn: Connection,
    tx: Sender<Dropped>,
    ctx: egui::Context,
}

impl State {
    fn send(&self, d: Dropped) {
        let _ = self.tx.send(d);
        self.ctx.request_repaint();
    }
}

/// Un fichier anonyme nommé, comme l'image que glisse un navigateur : `application/octet-stream;name="x.jpg"`
/// → (`x`, `jpg`) quand c'est une image.
fn named_image(mime: &str) -> Option<(String, String)> {
    let (kind, rest) = mime.split_once(';')?;
    if kind.trim() != "application/octet-stream" {
        return None;
    }
    let name = rest.trim().strip_prefix("name=")?.trim_matches('"');
    let p = std::path::Path::new(name);
    crate::paste::is_image(p).then(|| {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        (stem, p.extension().and_then(|s| s.to_str()).unwrap_or("png").to_ascii_lowercase())
    })
}

fn is_text(m: &str) -> bool {
    m == "text/plain" || m.starts_with("text/plain;") || m == "text/x-moz-url" || m == "UTF8_STRING"
}

/// Le type MIME qu'on annonce accepter : fichiers ou adresses, image, sinon texte (une adresse, une sélection).
fn pick(mimes: &[String]) -> Option<&str> {
    let first = |f: &dyn Fn(&str) -> bool| mimes.iter().find(|m| f(m)).map(String::as_str);
    first(&|m| m == URI_LIST)
        .or_else(|| first(&|m| crate::paste::image_ext(m).is_some() || named_image(m).is_some()))
        .or_else(|| first(&is_text))
}


/// Lit les données d'une offre pour un type (le source les écrit dans un tube).
fn receive(conn: &Connection, offer: &WlDataOffer, mime: &str) -> Option<Vec<u8>> {
    let (mut r, w) = std::io::pipe().ok()?;
    offer.receive(mime.to_string(), std::os::fd::AsFd::as_fd(&w));
    drop(w);
    conn.flush().ok()?;
    let mut out = vec![];
    r.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Ce que contient une offre déposée, lu dans l'ordre : fichiers locaux, image, adresses web.
fn read_drop(conn: &Connection, offer: &WlDataOffer, mimes: &[String]) -> Option<Dropped> {
    let mut urls = vec![];
    if mimes.iter().any(|m| m == URI_LIST)
        && let Some(data) = receive(conn, offer, URI_LIST)
    {
        let text = String::from_utf8_lossy(&data);
        let uris: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        if let Some(files) = crate::paste::files_in_text(&uris.join("\n")) {
            return Some(Dropped::Files(files));
        }
        urls = uris.iter().filter(|u| u.starts_with("http://") || u.starts_with("https://")).map(|u| u.to_string()).collect();
    }
    // l'image elle-même : `image/*`, ou le fichier nommé d'un navigateur
    let image = mimes.iter().find_map(|m| {
        crate::paste::image_ext(m).map(|e| (m, String::new(), e.to_string())).or_else(|| named_image(m).map(|(s, e)| (m, s, e)))
    });
    if let Some((mime, stem, ext)) = image
        && let Some(bytes) = receive(conn, offer, mime).filter(|b| !b.is_empty())
    {
        return Some(Dropped::Image { stem, ext, bytes });
    }
    if !urls.is_empty() {
        return Some(Dropped::Urls(urls));
    }
    // `text/x-moz-url` : l'adresse puis le titre, en UTF-16
    if mimes.iter().any(|m| m == "text/x-moz-url")
        && let Some(data) = receive(conn, offer, "text/x-moz-url")
    {
        let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let text = String::from_utf16_lossy(&units);
        if let Some(url) = text.lines().next().and_then(crate::paste::lone_url) {
            return Some(Dropped::Urls(vec![url.to_string()]));
        }
    }
    let plain = mimes.iter().find(|m| m.starts_with("text/plain;charset=utf-8")).or_else(|| mimes.iter().find(|m| is_text(m) && *m != "text/x-moz-url"))?;
    let text = String::from_utf8_lossy(&receive(conn, offer, plain)?).into_owned();
    Some(match crate::paste::lone_url(&text) {
        Some(url) => Dropped::Urls(vec![url.to_string()]),
        None if !text.is_empty() => Dropped::Text(text),
        None => return None,
    })
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(state: &mut Self, _: &WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state.mimes.insert(id.id(), vec![]);
            }
            wl_data_device::Event::Enter { serial, id, .. } => {
                let Some(offer) = id else { return };
                let mimes = state.mimes.remove(&offer.id()).unwrap_or_default();
                debug(|| format!("enter {mimes:?}"));
                match pick(&mimes) {
                    Some(m) => {
                        offer.accept(serial, Some(m.to_string()));
                        if offer.version() >= 3 {
                            offer.set_actions(DndAction::Copy, DndAction::Copy);
                        }
                        state.current = Some((offer, mimes));
                        state.send(Dropped::Hover(true));
                    }
                    None => {
                        offer.accept(serial, None);
                        offer.destroy();
                    }
                }
            }
            wl_data_device::Event::Leave => {
                if let Some((offer, _)) = state.current.take() {
                    offer.destroy();
                    state.send(Dropped::Hover(false));
                }
            }
            wl_data_device::Event::Drop => {
                let Some((offer, mimes)) = state.current.take() else { return };
                // la lecture attend le source : dans un fil à part, pour ne pas bloquer cette file
                let (conn, tx, ctx) = (state.conn.clone(), state.tx.clone(), state.ctx.clone());
                std::thread::spawn(move || {
                    let got = read_drop(&conn, &offer, &mimes);
                    debug(|| match &got {
                        Some(Dropped::Files(f)) => format!("drop fichiers {f:?}"),
                        Some(Dropped::Image { stem, ext, bytes }) => format!("drop image {stem}.{ext} ({} octets)", bytes.len()),
                        Some(Dropped::Text(t)) => format!("drop texte ({} caractères)", t.chars().count()),
                        Some(Dropped::Urls(u)) => format!("drop adresses {u:?}"),
                        _ => "drop : rien d'utilisable".into(),
                    });
                    if offer.version() >= 3 {
                        offer.finish();
                    }
                    offer.destroy();
                    let _ = conn.flush();
                    let _ = tx.send(Dropped::Hover(false));
                    if let Some(d) = got {
                        let _ = tx.send(d);
                    }
                    ctx.request_repaint();
                });
            }
            // le presse-papiers passe par arboard : on libère l'offre
            wl_data_device::Event::Selection { id: Some(offer) } => {
                state.mimes.remove(&offer.id());
                offer.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ())]);
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(state: &mut Self, offer: &WlDataOffer, event: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            state.mimes.entry(offer.id()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: wayland_client::protocol::wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlDataDeviceManager,
        _: wayland_client::protocol::wl_data_device_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Commence l'écoute sur la connexion Wayland de la fenêtre (rien hors Wayland).
pub fn start(cc: &eframe::CreationContext<'_>) -> Option<Dnd> {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    let RawDisplayHandle::Wayland(h) = cc.display_handle().ok()?.as_raw() else { return None };
    // SAFETY: l'affichage de winit vit jusqu'à la fin de la boucle d'événements ; l'écoute s'arrête avant
    // (`on_exit` → `Dnd::stop`).
    let backend = unsafe { Backend::from_foreign_display(h.display.as_ptr().cast()) };
    let conn = Connection::from_backend(backend);
    let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
    let qh = queue.handle();
    let manager: WlDataDeviceManager = globals.bind(&qh, 1..=3, ()).ok()?;
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).ok()?;
    let _device = manager.get_data_device(&seat, &qh, ());
    debug(|| format!("écoute Wayland (wl_data_device_manager v{})", manager.version()));
    let (tx, rx) = std::sync::mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let mut state = State { mimes: HashMap::new(), current: None, conn: conn.clone(), tx, ctx: cc.egui_ctx.clone() };
    let stopped = stop.clone();
    let thread = std::thread::Builder::new()
        .name("dnd-wayland".into())
        .spawn(move || {
            let _keep = (manager, seat, _device);
            while !stopped.load(Ordering::Relaxed) {
                if queue.dispatch_pending(&mut state).is_err() || conn.flush().is_err() {
                    break;
                }
                let Some(guard) = queue.prepare_read() else { continue };
                let mut p = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: un seul descripteur, valide tant que la garde vit
                let n = unsafe { libc::poll(&mut p, 1, 200) };
                if n > 0 && guard.read().is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some(Dnd { rx, stop, thread: Some(thread) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_offer() {
        let m: Vec<String> = ["text/x-moz-url", "text/html", "text/plain;charset=utf-8", "application/octet-stream;name=\"Shadow_2752.jpg\""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick(&m), Some("application/octet-stream;name=\"Shadow_2752.jpg\""));
        assert_eq!(named_image(&m[3]), Some(("Shadow_2752".into(), "jpg".into())));
        assert_eq!(named_image("application/octet-stream;name=\"a.pdf\""), None);
        assert_eq!(pick(&["text/html".to_string()]), None);
    }

    #[test]
    fn urls() {
        assert_eq!(crate::paste::lone_url(" https://x.org/a.jpg?b=1\n"), Some("https://x.org/a.jpg?b=1"));
        assert_eq!(crate::paste::lone_url("voir https://x.org"), None);
    }
}
