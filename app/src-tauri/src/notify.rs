//! System notifications. A click opens Khairan, on the notification's route when it has one
//! (answer ready, summary…).
//!
//! - macOS: `tauri-plugin-notification` does not report clicks. Khairan delivers its notifications
//!   itself (`NSUserNotificationCenter`) and installs one delegate at start-up, which AppKit calls
//!   on the main thread when a notification is clicked: nothing waits for a click, so an ignored
//!   notification costs nothing and any number of them stay clickable (#1000). Without a bundle
//!   identifier (`tauri dev`), the notification center is unavailable and the plugin is used,
//!   without clicks.
//! - Windows: Khairan shows its notifications itself too (`win`). The plugin listens to a click only
//!   while the notification is on the screen; a few seconds later it is in the notification centre,
//!   where « Do not disturb » (a presentation, an app in full screen) puts it at once, and a click
//!   there did nothing.
//! - Linux: the plugin reports the click (`tap`) to the handler registered by [`init`]; the route
//!   travels in `extra`.

use tauri::AppHandle;
#[cfg(any(target_os = "macos", windows))]
use tauri::Manager;

/// Click handler for notifications: opens Khairan, on the notification's route if it has one.
/// Called once, on the main thread, at start-up.
pub(crate) fn init(app: &AppHandle) {
    // On Windows, each notification listens to its own click.
    #[cfg(windows)]
    let _ = app;
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        use tauri_plugin_notification::NotificationExt;
        let handle = app.clone();
        let _ = app.notification().on_action(move |performed| {
            if performed.action_id() != "tap" {
                return;
            }
            let route = performed.notification().and_then(|n| n.extra().get("route")).and_then(|v| v.as_str()).map(String::from);
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || crate::tray::show_main(&h, route.as_deref()));
        });
    }
    #[cfg(target_os = "macos")]
    mac::init(app);
}

/// The notice that listening goes on after the call the meeting started from has ended (#1291).
/// On macOS and Windows its « Arrêter l’écoute » button stops listening for `notice`; on Linux the
/// notification opens the Live screen, where the same message and button are.
pub(crate) fn show_call_end(app: &AppHandle, notice: u64, title: &str, body: &str) {
    #[cfg(any(target_os = "macos", windows))]
    let label = {
        let lang = app.try_state::<crate::AppState>().map(|s| s.core.settings().lang().to_string()).unwrap_or_else(|| "fr".into());
        khairan_core::i18n::tr(&lang, "Arrêter l’écoute", "Stop listening")
    };
    #[cfg(target_os = "macos")]
    if mac::ready() {
        let (title, body) = (title.to_string(), body.to_string());
        if let Err(e) = app.run_on_main_thread(move || mac::deliver_call_end(&title, &body, notice, &label)) {
            tracing::warn!("notification: {e}");
        }
        return;
    }
    #[cfg(windows)]
    win::show(app, title, body, Entry::call_end(notice), Some(label));
    #[cfg(not(windows))]
    {
        #[cfg(not(target_os = "macos"))]
        let _ = notice;
        show(app, title, body, Some("/live"));
    }
}

pub(crate) fn show(app: &AppHandle, title: &str, body: &str, route: Option<&str>) {
    #[cfg(target_os = "macos")]
    if mac::ready() {
        let (title, body, route) = (title.to_string(), body.to_string(), route.map(String::from));
        // The notification center and the click delegate live on the main thread.
        if let Err(e) = app.run_on_main_thread(move || mac::deliver(&title, &body, route)) {
            tracing::warn!("notification: {e}");
        }
        return;
    }
    #[cfg(windows)]
    win::show(app, title, body, Entry::open(route.map(String::from)), None);
    #[cfg(not(windows))]
    {
        use tauri_plugin_notification::NotificationExt;
        let n = app.notification().builder().title(title).body(body);
        #[cfg(not(target_os = "macos"))]
        let n = match route {
            Some(route) => n.extra("route", route),
            None => n,
        };
        #[cfg(target_os = "macos")]
        let _ = route;
        if let Err(e) = n.show() {
            tracing::warn!("notification : {e}");
        }
    }
}

/// What a click on a notification does: the route it opens, and, for a call-end notice (#1291),
/// the notice its « Arrêter l’écoute » button stops listening for.
#[cfg(any(target_os = "macos", windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    route: Option<String>,
    stop_notice: Option<u64>,
}

#[cfg(any(target_os = "macos", windows, test))]
impl Entry {
    fn open(route: Option<String>) -> Self {
        Self { route, stop_notice: None }
    }

    /// A call-end notice (#1291): its body opens the Live screen, its button stops listening for
    /// `notice` only.
    fn call_end(notice: u64) -> Self {
        Self { route: Some("/live".into()), stop_notice: Some(notice) }
    }
}

/// What a click on a notification does.
#[cfg(any(target_os = "macos", windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum ClickAction {
    /// The button of a call-end notice: stop listening for its notice (#1291).
    StopListening { notice: u64 },
    /// Open Khairan, on this route if there is one.
    Open { route: Option<String> },
}

/// The action of a click. Only the button of a call-end notice stops listening, and only for its
/// own notice. Any other click, the body of a notification, or the button of one whose entry was
/// forgotten, opens Khairan on the notification's route (the home page when unknown).
#[cfg(any(target_os = "macos", windows, test))]
fn click_action(entry: Option<&Entry>, on_button: bool) -> ClickAction {
    match entry {
        Some(Entry { stop_notice: Some(notice), .. }) if on_button => ClickAction::StopListening { notice: *notice },
        Some(entry) => ClickAction::Open { route: entry.route.clone() },
        None => ClickAction::Open { route: None },
    }
}

/// The button of a call-end notice: asks the core to stop listening for `notice`, which it does only
/// while that notice is the current one (#1291). When it does not stop, or the stop fails, Khairan
/// opens on the Live screen, where the state is shown.
#[cfg(any(target_os = "macos", windows))]
fn stop_call_end(app: &AppHandle, notice: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(st) = app.try_state::<crate::AppState>() else { return };
        let stopped = match st.core.stop_after_call_end(notice).await {
            Ok(stopped) => stopped,
            Err(e) => {
                tracing::warn!("call-end notice: listening not stopped: {e:#}");
                false
            }
        };
        if !stopped {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::tray::show_main(&handle, Some("/live")));
        }
    });
}

/// Entries of the notifications delivered by this process, by notification identifier, so a click
/// can open the right page. Notification Center never says when a notification is removed without
/// a click, so only the most recent [`Routes::CAPACITY`] are kept: a click on an older one opens
/// Khairan on its home page.
#[cfg(any(target_os = "macos", test))]
struct Routes {
    next: u64,
    entries: std::collections::VecDeque<(String, Entry)>,
}

#[cfg(any(target_os = "macos", test))]
impl Routes {
    const CAPACITY: usize = 64;

    const fn new() -> Self {
        Self { next: 0, entries: std::collections::VecDeque::new() }
    }

    /// Records a new notification and returns its identifier, unique within this process and
    /// across launches (`launch` tells launches apart), since Notification Center replaces a
    /// delivered notification that has the same identifier.
    fn add(&mut self, launch: u128, route: Option<String>) -> String {
        self.push(launch, Entry::open(route))
    }

    fn add_call_end(&mut self, launch: u128, notice: u64) -> String {
        self.push(launch, Entry::call_end(notice))
    }

    fn push(&mut self, launch: u128, entry: Entry) -> String {
        self.next += 1;
        let id = format!("steno-{launch}-{}", self.next);
        if self.entries.len() == Self::CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((id.clone(), entry));
        id
    }

    /// What a clicked notification does (`None`: unknown), forgotten afterwards.
    fn take(&mut self, id: &str) -> Option<Entry> {
        let i = self.entries.iter().position(|(known, _)| known == id)?;
        self.entries.remove(i).map(|(_, entry)| entry)
    }
}

#[cfg(target_os = "macos")]
#[expect(deprecated, reason = "NSUserNotification still works; UserNotifications needs a signed app and a permission prompt")]
mod mac {
    use super::{ClickAction, Routes, click_action, stop_call_end};
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::{
        NSBundle, NSString, NSUserNotification, NSUserNotificationActivationType, NSUserNotificationCenter,
        NSUserNotificationCenterDelegate,
    };
    use std::sync::{Mutex, OnceLock};
    use tauri::AppHandle;

    /// The app, for the click delegate; set once the delegate is installed.
    static APP: OnceLock<AppHandle> = OnceLock::new();
    static ROUTES: Mutex<Routes> = Mutex::new(Routes::new());

    /// Tells this launch's notification identifiers apart from the previous launches'.
    fn launch() -> u128 {
        static LAUNCH: OnceLock<u128> = OnceLock::new();
        *LAUNCH.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default())
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this class does not implement
        // `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "StenoNotificationClickDelegate"]
        struct ClickDelegate;

        // SAFETY: NSObjectProtocol has no extra requirements.
        unsafe impl NSObjectProtocol for ClickDelegate {}

        // SAFETY: the method below has the signature the protocol declares.
        unsafe impl NSUserNotificationCenterDelegate for ClickDelegate {
            #[unsafe(method(userNotificationCenter:didActivateNotification:))]
            fn did_activate(&self, center: &NSUserNotificationCenter, notification: &NSUserNotification) {
                clicked(center, notification);
            }
        }
    );

    impl ClickDelegate {
        #[expect(unsafe_code, reason = "a class defined with `define_class!` is initialised with `msg_send!`")]
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: `init` is NSObject's designated initialiser, which this class inherits
            // unchanged; it returns the initialised object.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Installs the click delegate (main thread, once). Leaves the plugin in charge when the
    /// process has no bundle identifier: `defaultUserNotificationCenter` has no center for it.
    #[expect(unsafe_code, reason = "`setDelegate` does not retain the delegate")]
    pub(super) fn init(app: &AppHandle) {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::warn!("notifications: not on the main thread, clicks are not handled");
            return;
        };
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            tracing::info!("notifications: no bundle identifier (development build), clicks are not handled");
            return;
        }
        if APP.set(app.clone()).is_err() {
            return;
        }
        let delegate = ClickDelegate::new(mtm);
        let center = NSUserNotificationCenter::defaultUserNotificationCenter();
        // SAFETY: the center keeps an unretained reference to its delegate; this one is leaked
        // just below, so it stays alive until the process exits.
        unsafe { center.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
        std::mem::forget(delegate);
        let _ = launch();
    }

    /// Whether [`init`] installed the click delegate.
    pub(super) fn ready() -> bool {
        APP.get().is_some()
    }

    /// Shows a notification (main thread); its route waits in [`ROUTES`] for a click.
    pub(super) fn deliver(title: &str, body: &str, route: Option<String>) {
        let id = ROUTES.lock().map(|mut r| r.add(launch(), route)).unwrap_or_default();
        post(title, body, &id);
    }

    /// Shows a call-end notice (main thread, #1291): its body opens the Live screen, and its button,
    /// titled `label`, stops listening for `notice` only.
    pub(super) fn deliver_call_end(title: &str, body: &str, notice: u64, label: &str) {
        let id = ROUTES.lock().map(|mut r| r.add_call_end(launch(), notice)).unwrap_or_default();
        let n = notification(title, body, &id);
        n.setHasActionButton(true);
        n.setActionButtonTitle(&NSString::from_str(label));
        NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&n);
    }

    fn post(title: &str, body: &str, id: &str) {
        let n = notification(title, body, id);
        NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&n);
    }

    fn notification(title: &str, body: &str, id: &str) -> Retained<NSUserNotification> {
        let n = NSUserNotification::new();
        n.setTitle(Some(&NSString::from_str(title)));
        n.setInformativeText(Some(&NSString::from_str(body)));
        n.setIdentifier(Some(&NSString::from_str(id)));
        n
    }

    /// A notification was clicked (main thread): removes it from Notification Center, then does
    /// what [`click_action`] says.
    fn clicked(center: &NSUserNotificationCenter, notification: &NSUserNotification) {
        let entry = notification.identifier().and_then(|id| ROUTES.lock().ok().and_then(|mut r| r.take(&id.to_string())));
        center.removeDeliveredNotification(notification);
        let on_button = notification.activationType() == NSUserNotificationActivationType::ActionButtonClicked;
        match click_action(entry.as_ref(), on_button) {
            ClickAction::StopListening { notice } => {
                if let Some(app) = APP.get() {
                    stop_call_end(app, notice);
                }
            }
            ClickAction::Open { route } => {
                if let Some(app) = APP.get() {
                    crate::tray::show_main(app, route.as_deref());
                }
            }
        }
    }
}

/// Windows shows nothing of a notification that holds a character XML refuses.
#[cfg(any(windows, test))]
fn for_xml(text: &str) -> String {
    let refused = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r') || matches!(c, '\u{fffe}' | '\u{ffff}');
    text.replace(refused, " ")
}

#[cfg(windows)]
mod win {
    use super::{ClickAction, Entry, click_action, stop_call_end};
    use ::windows::{
        Data::Xml::Dom::{XmlDocument, XmlElement},
        Foundation::TypedEventHandler,
        UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
        core::{HSTRING, IInspectable, Interface, Ref, Result, h},
    };
    use tauri::AppHandle;

    /// PowerShell's name, for a program that is not installed: Windows shows nothing under a name
    /// that no shortcut of the Start menu has.
    const POWERSHELL: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

    /// What Windows says of a click on the button.
    pub(super) const BUTTON: &str = "button";

    /// Shows a notification, with a button titled `button` if there is one. A click does what
    /// [`click_action`] says for as long as Khairan runs, wherever the notification is by then. Windows tells
    /// of a click in the notification centre because the installer writes the name used here in the registry
    /// (`installer-hooks.nsh`): of a name that only a shortcut has, it tells none.
    pub(super) fn show(app: &AppHandle, title: &str, body: &str, entry: Entry, button: Option<String>) {
        let (app, title, body) = (app.clone(), title.to_string(), body.to_string());
        // Another program of Windows draws it: never waited for on the main thread.
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = deliver(&app, &title, &body, entry, button.as_deref()) {
                tracing::warn!("notification: {e}");
            }
        });
    }

    fn deliver(app: &AppHandle, title: &str, body: &str, entry: Entry, button: Option<&str>) -> Result<()> {
        let toast = toast(title, body, button)?;
        let handle = app.clone();
        toast.Activated(&TypedEventHandler::new(move |_: Ref<'_, ToastNotification>, told: Ref<'_, IInspectable>| {
            let said = told.ok().and_then(|told| told.cast::<ToastActivatedEventArgs>()?.Arguments());
            match click_action(Some(&entry), said.is_ok_and(|said| said == BUTTON)) {
                ClickAction::StopListening { notice } => stop_call_end(&handle, notice),
                ClickAction::Open { route } => {
                    let h = handle.clone();
                    let _ = handle.run_on_main_thread(move || crate::tray::show_main(&h, route.as_deref()));
                }
            }
            Ok(())
        }))?;
        let name = if tauri::is_dev() { POWERSHELL } else { &app.config().identifier };
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(name))?.Show(&toast)
    }

    /// What Windows draws: the title, the text under it, and the button. Without a sound, as on the
    /// other systems.
    pub(super) fn toast(title: &str, body: &str, button: Option<&str>) -> Result<ToastNotification> {
        let xml = XmlDocument::new()?;
        let actions =
            if button.is_some() { format!("<actions><action content='' arguments='{BUTTON}'/></actions>") } else { String::new() };
        xml.LoadXml(&HSTRING::from(format!(
            "<toast><visual><binding template='ToastGeneric'><text/><text/></binding></visual>{actions}<audio silent='true'/></toast>"
        )))?;
        let texts = xml.GetElementsByTagName(h!("text"))?;
        texts.Item(0)?.SetInnerText(&HSTRING::from(super::for_xml(title)))?;
        texts.Item(1)?.SetInnerText(&HSTRING::from(super::for_xml(body)))?;
        if let Some(button) = button {
            let action: XmlElement = xml.GetElementsByTagName(h!("action"))?.Item(0)?.cast()?;
            action.SetAttribute(h!("content"), &HSTRING::from(button))?;
        }
        ToastNotification::CreateToastNotification(&xml)
    }
}

#[cfg(test)]
mod tests {
    use super::{ClickAction, Entry, Routes, click_action, for_xml};

    /// A title copied from Word or PowerPoint may hold a vertical tab, their line break, and a message the colours of a terminal.
    #[test]
    fn a_notification_is_not_lost_for_a_character_that_xml_refuses() {
        assert_eq!(for_xml("Revue\u{b}hebdo \u{1b}[31m\0\u{ffff}"), "Revue hebdo  [31m  ");
        let kept = "« Comité <A & B> » : \"c’est bon\"\r\n\tVoir ⏱";
        assert_eq!(for_xml(kept), kept);
    }

    /// Windows gets the words as they are, those that XML would take for its own marks too.
    #[cfg(windows)]
    #[test]
    fn a_notification_of_windows_says_its_words() {
        for (title, body) in
            [("⏱ Moment marqué (01:09)", ""), ("Compte rendu prêt", "« Comité <A & B> » : \"c’est bon\"\nVoir les décisions")]
        {
            let texts =
                super::win::toast(title, body, None).unwrap().Content().unwrap().GetElementsByTagName(::windows::core::h!("text")).unwrap();
            assert_eq!([0, 1].map(|i| texts.Item(i).unwrap().InnerText().unwrap().to_string()), [title, body]);
        }
    }

    /// The notice of a call that has ended has its button, as on macOS, and the others none.
    #[cfg(windows)]
    #[test]
    fn a_notification_of_windows_has_the_button_it_is_given() {
        use ::windows::{
            Data::Xml::Dom::XmlElement,
            core::{Interface, h},
        };
        let buttons = |label| {
            let found = super::win::toast("Titre", "Texte", label).unwrap().Content().unwrap().GetElementsByTagName(h!("action")).unwrap();
            let button = |i| found.Item(i).unwrap().cast::<XmlElement>().unwrap();
            let said = |i| [h!("content"), h!("arguments")].map(|name| button(i).GetAttribute(name).unwrap().to_string());
            (0..found.Length().unwrap()).map(said).collect::<Vec<_>>()
        };
        assert_eq!(buttons(Some("Arrêter l’écoute")), [["Arrêter l’écoute", super::win::BUTTON]]);
        assert!(buttons(None).is_empty());
    }

    /// The route a click opens, if the notification has one.
    fn route(entry: Option<Entry>) -> Option<String> {
        entry.and_then(|e| e.route)
    }

    /// Each notification gets its own identifier, which a click turns back into its route, once.
    #[test]
    fn a_click_finds_the_route_of_its_notification() {
        let mut routes = Routes::new();
        let live = routes.add(7, Some("/live".into()));
        let plain = routes.add(7, None);
        let settings = routes.add(7, Some("/settings?section=audio".into()));
        assert_ne!(live, settings);
        assert_ne!(live, plain);
        assert_eq!(route(routes.take(&settings)).as_deref(), Some("/settings?section=audio"));
        assert_eq!(route(routes.take(&live)).as_deref(), Some("/live"));
        assert_eq!(route(routes.take(&plain)), None);
        assert_eq!(routes.take(&live), None, "a route is used once");
        assert_eq!(routes.take("steno-1-1"), None, "a notification from another launch");
    }

    /// Identifiers differ between launches, so a new notification never replaces an old one.
    #[test]
    fn identifiers_differ_between_launches() {
        assert_ne!(Routes::new().add(1, None), Routes::new().add(2, None));
    }

    /// Only the most recent notifications are remembered: the oldest route is dropped first, and
    /// any number of notifications can be shown.
    #[test]
    fn only_the_most_recent_routes_are_kept() {
        let mut routes = Routes::new();
        let ids: Vec<String> = (0..Routes::CAPACITY + 1).map(|i| routes.add(1, Some(format!("/r{i}")))).collect();
        assert_eq!(routes.entries.len(), Routes::CAPACITY);
        assert_eq!(routes.take(&ids[0]), None);
        assert_eq!(route(routes.take(&ids[1])).as_deref(), Some("/r1"));
        assert_eq!(route(routes.take(&ids[Routes::CAPACITY])).as_deref(), Some(&*format!("/r{}", Routes::CAPACITY)));
    }

    /// A call-end notice (#1291): its body opens the Live screen, its button stops listening for
    /// its own notice, and a click is used once.
    #[test]
    fn a_call_end_notice_opens_the_live_screen_and_stops_its_own_notice() {
        let mut routes = Routes::new();
        let id = routes.add_call_end(7, 42);
        assert_eq!(routes.take(&id), Some(Entry { route: Some("/live".into()), stop_notice: Some(42) }));
        assert_eq!(routes.take(&id), None, "a click is used once");
    }

    /// Ordinary notifications have a button too (with the "Alerts" style): its click opens Khairan
    /// on the route, as a click on the body does.
    #[test]
    fn the_button_of_an_ordinary_notification_opens_its_route() {
        let entry = Entry { route: Some("/settings?section=audio".into()), stop_notice: None };
        assert_eq!(click_action(Some(&entry), true), ClickAction::Open { route: Some("/settings?section=audio".into()) });
    }

    /// The button of a call-end notice stops listening for its own notice only.
    #[test]
    fn the_button_of_a_call_end_notice_stops_its_notice() {
        let entry = Entry { route: Some("/live".into()), stop_notice: Some(42) };
        assert_eq!(click_action(Some(&entry), true), ClickAction::StopListening { notice: 42 });
    }

    /// A click on the body of a call-end notice only opens the Live screen.
    #[test]
    fn the_body_of_a_call_end_notice_opens_the_live_screen() {
        let entry = Entry { route: Some("/live".into()), stop_notice: Some(42) };
        assert_eq!(click_action(Some(&entry), false), ClickAction::Open { route: Some("/live".into()) });
    }

    /// A forgotten notification (its entry is gone) still opens Khairan when its button is clicked.
    #[test]
    fn the_button_of_an_unknown_notification_opens_khairan() {
        assert_eq!(click_action(None, true), ClickAction::Open { route: None });
    }
}
