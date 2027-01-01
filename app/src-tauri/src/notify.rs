//! System notifications. A click opens Khairan, on the notification's route when it has one
//! (answer ready, summary…).
//!
//! - macOS: `tauri-plugin-notification` does not report clicks. Khairan delivers its notifications
//!   itself (`NSUserNotificationCenter`) and installs one delegate at start-up, which AppKit calls
//!   on the main thread when a notification is clicked: nothing waits for a click, so an ignored
//!   notification costs nothing and any number of them stay clickable (#1000). Without a bundle
//!   identifier (`tauri dev`), the notification center is unavailable and the plugin is used,
//!   without clicks.
//! - Windows: Khairan shows its notifications itself too, and Windows calls it for a click (`win`), on the
//!   screen, in the notification centre and once Khairan has quit. The plugin listens to a click only
//!   while the notification is on the screen, which « Do not disturb » (a presentation, an app in full
//!   screen) keeps it from. A Khairan opened « as an administrator » cannot be called: Windows starts another
//!   one, and tells the first, through the notification itself, once that one has answered ([`answered_for_another`]).
//! - Linux: the plugin reports the click (`tap`) to the handler registered by [`init`]; the route
//!   travels in `extra`.

#[cfg(any(windows, test))]
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::AppHandle;
#[cfg(any(target_os = "macos", windows))]
use tauri::Manager;

/// Click handler for notifications: opens Khairan, on the notification's route if it has one.
/// Called once, on the main thread, at start-up.
pub(crate) fn init(app: &AppHandle) {
    #[cfg(windows)]
    win::init(app);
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

/// Takes back the notifications that the system still lists, once the data they speak of is deleted: they say the titles of the
/// meetings. Those of Linux are the desktop's: the plugin keeps no hold on them.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn take_back(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if mac::ready()
        && let Err(e) = app.run_on_main_thread(mac::take_back)
    {
        tracing::warn!("notifications: the system still lists them: {e}");
    }
    #[cfg(windows)]
    win::take_back(app);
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

/// A notification was clicked: does what [`click_action`] says of the one whose identifier is `id`, once.
#[cfg(any(target_os = "macos", windows))]
fn clicked(app: &AppHandle, id: Option<&str>, on_button: bool) {
    let action = ROUTES.lock().unwrap_or_else(|e| e.into_inner()).click(id, on_button);
    match action {
        Some(ClickAction::StopListening { notice }) => stop_call_end(app, notice),
        Some(ClickAction::Open { route }) => {
            // Its window is made in a second or two: when the click started Khairan, or after it was closed for long.
            #[cfg(windows)]
            if app.get_webview_window("main").is_none() {
                drop(win::hold_the_front(std::time::Duration::from_secs(10)));
            }
            crate::tray::show_main(app, route.as_deref());
        }
        None => {}
    }
}

/// Whether Windows started this program for a click on a notification (`installer-hooks.nsh`).
#[cfg(any(windows, test))]
fn started_for_a_click(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| a == "-Embedding")
}

/// Whether Windows started this program for a click while another Khairan is open, which it cannot call. The click is then answered,
/// and there is nothing more to do here. `khairan daemon`, which shows no window, is not another Khairan.
#[cfg(windows)]
pub(crate) fn answered_for_another() -> bool {
    // Asked at each start: the next Khairan sees this one from now on.
    let another = win::another_has(::windows::core::h!("app.khairan.app-open"));
    let answers = another && started_for_a_click(&std::env::args().collect::<Vec<_>>());
    if answers {
        tracing::info!("started for a click on a notification of the Khairan that is open");
        win::answer();
    }
    answers
}

#[cfg(any(target_os = "macos", windows))]
static ROUTES: std::sync::Mutex<Routes> = std::sync::Mutex::new(Routes::new());

/// Tells this launch's notification identifiers apart from the previous launches'.
#[cfg(any(target_os = "macos", windows))]
fn launch() -> u128 {
    static LAUNCH: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    *LAUNCH.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default())
}

/// Entries of the notifications delivered by this process, by notification identifier, so a click
/// can open the right page. The system never says when a notification is removed without
/// a click, so only the most recent [`Routes::CAPACITY`] are kept: a click on an older one opens
/// Khairan on its home page.
#[cfg(any(target_os = "macos", windows, test))]
struct Routes {
    next: u64,
    /// `None`: this one was clicked.
    entries: std::collections::VecDeque<(String, Option<Entry>)>,
}

#[cfg(any(target_os = "macos", windows, test))]
impl Routes {
    const CAPACITY: usize = 64;

    const fn new() -> Self {
        Self { next: 0, entries: std::collections::VecDeque::new() }
    }

    #[cfg(any(target_os = "macos", test))]
    fn add(&mut self, launch: u128, route: Option<String>) -> String {
        self.push(launch, Entry::open(route))
    }

    #[cfg(any(target_os = "macos", test))]
    fn add_call_end(&mut self, launch: u128, notice: u64) -> String {
        self.push(launch, Entry::call_end(notice))
    }

    /// Records a new notification and returns its identifier, unique within this process and
    /// across launches (`launch` tells launches apart), since Notification Center replaces a
    /// delivered notification that has the same identifier.
    fn push(&mut self, launch: u128, entry: Entry) -> String {
        self.next += 1;
        let id = format!("steno-{launch}-{}", self.next);
        if self.entries.len() == Self::CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((id.clone(), Some(entry)));
        id
    }

    /// What a click on the notification `id` does. `None`: nothing more, Windows may tell of one click in two ways.
    fn click(&mut self, id: Option<&str>, on_button: bool) -> Option<ClickAction> {
        match self.entries.iter_mut().find(|(known, _)| id == Some(known)) {
            Some((_, entry)) => entry.take().map(|entry| click_action(Some(&entry), on_button)),
            None => Some(click_action(None, on_button)),
        }
    }
}

#[cfg(target_os = "macos")]
#[expect(deprecated, reason = "NSUserNotification still works; UserNotifications needs a signed app and a permission prompt")]
mod mac {
    use super::{ROUTES, launch};
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::{
        NSBundle, NSString, NSUserNotification, NSUserNotificationActivationType, NSUserNotificationCenter,
        NSUserNotificationCenterDelegate,
    };
    use std::sync::OnceLock;
    use tauri::AppHandle;

    /// The app, for the click delegate; set once the delegate is installed.
    static APP: OnceLock<AppHandle> = OnceLock::new();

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

    /// Takes every notification of Khairan out of Notification Center (main thread).
    pub(super) fn take_back() {
        NSUserNotificationCenter::defaultUserNotificationCenter().removeAllDeliveredNotifications();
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
    /// what it is for.
    fn clicked(center: &NSUserNotificationCenter, notification: &NSUserNotification) {
        let id = notification.identifier().map(|id| id.to_string());
        center.removeDeliveredNotification(notification);
        let on_button = notification.activationType() == NSUserNotificationActivationType::ActionButtonClicked;
        if let Some(app) = APP.get() {
            super::clicked(app, id.as_deref(), on_button);
        }
    }
}

/// Windows shows nothing of a notification that holds a character XML refuses.
#[cfg(any(windows, test))]
fn for_xml(text: &str) -> String {
    let refused = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r') || matches!(c, '\u{fffe}' | '\u{ffff}');
    text.replace(refused, " ")
}

/// What the button of a notification says to Windows, before the identifier.
#[cfg(any(windows, test))]
const BUTTON: &str = "button ";

/// The identifier of the notification that Windows tells of a click on, and whether it was on its button.
#[cfg(any(windows, test))]
fn told(said: &str) -> (&str, bool) {
    said.strip_prefix(BUTTON).map_or((said, false), |id| (id, true))
}

/// Shows a notification asked for when those of before had been taken back `asked` times, unless they were again since: what shows
/// one and what takes them all back do not wait for each other. Taken back at once when that came as it was being shown.
#[cfg(any(windows, test))]
fn show_in_time(asked: u64, taken_back: &AtomicU64, show: impl FnOnce(), take_back: impl FnOnce()) {
    let too_late = || taken_back.load(Ordering::SeqCst) != asked;
    if too_late() {
        return;
    }
    show();
    if too_late() {
        take_back();
    }
}

#[cfg(windows)]
mod win {
    use super::{AtomicU64, BUTTON, Entry, Ordering, ROUTES, launch, show_in_time, told};
    use ::windows::{
        Data::Xml::Dom::{XmlDocument, XmlElement},
        Foundation::TypedEventHandler,
        UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
        Win32::{
            Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        },
        core::{HSTRING, IInspectable, Interface, Ref, Result, h},
    };
    use std::{
        ptr::{null, null_mut},
        sync::mpsc,
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };
    use tauri::AppHandle;
    use windows_sys::{
        Win32::UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, MSG, PM_REMOVE,
            PeekMessageW, SW_SHOW, SetForegroundWindow, ShowWindow, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
        },
        w,
    };

    /// PowerShell's name, for a program that is not installed: Windows shows nothing under a name
    /// that no shortcut of the Start menu has.
    const POWERSHELL: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

    /// Asks Windows to tell of the clicks. When one of them started Khairan, Windows waits for this.
    pub(super) fn init(app: &AppHandle) {
        let app = app.clone();
        // A thread of its own: the calls then come on threads of Windows', and not through the window's messages.
        thread::spawn(move || {
            if let Err(e) = class::register(move |said| clicked(&app, said)) {
                tracing::warn!("notifications: clicks are not handled: {e}");
            }
        });
    }

    fn clicked(app: &AppHandle, said: &str) {
        let (id, on_button) = told(said);
        super::clicked(app, Some(id), on_button);
    }

    /// Whether another program of the user has this name. Taken for as long as this one runs.
    #[expect(unsafe_code, reason = "a name that programs share")]
    pub(super) fn another_has(name: &HSTRING) -> bool {
        // SAFETY: `name` ends with a zero and is valid during this call. What Windows gives is never closed: it holds the name.
        match unsafe { CreateMutexW(None, false, name) } {
            Ok(_) => {
                // SAFETY: it takes nothing.
                let said = unsafe { GetLastError() };
                said == ERROR_ALREADY_EXISTS
            }
            // One opened as an administrator shares nothing with the others.
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    }

    /// Comes to the front, with a window that is never drawn, for one that is still to come. It leaves once another window is there, and
    /// after `most` at the longest.
    ///
    /// Without it, Windows 10 leaves behind the others the window that Khairan makes once a click has started it, and that of a Khairan
    /// opened as an administrator, for which another one answers.
    #[expect(unsafe_code, reason = "a window that is there at once, which Tauri's are not")]
    pub(super) fn hold_the_front(most: Duration) -> JoinHandle<()> {
        let (there, is_there) = mpsc::channel();
        let holds = thread::spawn(move || {
            let until = Instant::now() + most;
            // SAFETY: the class is one of Windows', both strings end with a zero, and nothing else is given.
            let window = unsafe {
                let style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
                CreateWindowExW(style, w!("Static"), w!(""), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null())
            };
            // SAFETY: this thread made it.
            unsafe { ShowWindow(window, SW_SHOW) };
            // SAFETY: the same.
            unsafe { SetForegroundWindow(window) };
            let _ = there.send(());
            // SAFETY: it takes nothing.
            while Instant::now() < until && !window.is_null() && unsafe { GetForegroundWindow() } == window {
                let mut message = MSG::default();
                // SAFETY: `message` is valid for writes during this call.
                while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    // SAFETY: Windows has just written it.
                    unsafe { DispatchMessageW(&message) };
                }
                thread::sleep(Duration::from_millis(10));
            }
            // SAFETY: this thread made it.
            unsafe { DestroyWindow(window) };
        });
        let _ = is_there.recv_timeout(Duration::from_secs(1));
        holds
    }

    /// See [`super::answered_for_another`].
    #[expect(unsafe_code, reason = "Windows brings to the front only the program that it calls, which has to let the other one come")]
    pub(super) fn answer() {
        let (tell, called) = mpsc::channel();
        let registered = class::register(move |said| {
            // A button opens nothing: the user stays where they are.
            let holds = (!told(said).1).then(|| hold_the_front(Duration::from_secs(3)));
            // SAFETY: it takes a number.
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            let _ = tell.send(holds);
        });
        if registered.is_ok()
            && let Ok(holds) = called.recv_timeout(Duration::from_secs(5))
        {
            // The answer is on its way, then the window of the other Khairan.
            thread::sleep(Duration::from_millis(200));
            if let Some(holds) = holds {
                let _ = holds.join();
            }
        }
    }

    /// What Windows calls for a click on a notification, in the form that it asks for (COM).
    #[expect(unsafe_code, reason = "Windows calls it with raw pointers, and `implement` writes the table of its functions")]
    pub(super) mod class {
        use ::windows::{
            Win32::{
                Foundation::CLASS_E_NOAGGREGATION,
                System::Com::{
                    CLSCTX_LOCAL_SERVER, CoIncrementMTAUsage, CoRegisterClassObject, IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
                },
                UI::Notifications::{INotificationActivationCallback, INotificationActivationCallback_Impl, NOTIFICATION_USER_INPUT_DATA},
            },
            core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, Result, implement},
        };
        use std::{ffi::c_void, sync::Arc};

        /// Its name. The installer writes it in the registry beside that of Khairan's notifications (`installer-hooks.nsh`), with
        /// the program that Windows starts first when Khairan has quit.
        pub(in super::super) const NAME: GUID = GUID::from_u128(0x0dc7fd01_924d_48f1_96bd_6afa05836f2b);

        /// Calls `on_click` with what a clicked notification says, for as long as Khairan runs.
        pub(in super::super) fn register(on_click: impl Fn(&str) + Send + Sync + 'static) -> Result<()> {
            // SAFETY: it takes nothing. Never undone: the calls need it for as long as Khairan runs.
            unsafe { CoIncrementMTAUsage() }?;
            let factory: IClassFactory = Factory(Arc::new(on_click)).into();
            // SAFETY: the name is a constant, and Windows keeps a reference to `factory`.
            unsafe { CoRegisterClassObject(&NAME, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) }?;
            Ok(())
        }

        type OnClick = Arc<dyn Fn(&str) + Send + Sync>;

        #[implement(IClassFactory)]
        struct Factory(OnClick);

        impl IClassFactory_Impl for Factory_Impl {
            fn CreateInstance(&self, outer: Ref<'_, IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
                if !outer.is_null() {
                    return Err(CLASS_E_NOAGGREGATION.into());
                }
                let clicked: INotificationActivationCallback = Clicked(self.0.clone()).into();
                // SAFETY: Windows gives the interface that it wants and where to write it, both valid during this call.
                unsafe { clicked.query(iid, object) }.ok()
            }

            fn LockServer(&self, _: BOOL) -> Result<()> {
                Ok(())
            }
        }

        #[implement(INotificationActivationCallback)]
        struct Clicked(OnClick);

        impl INotificationActivationCallback_Impl for Clicked_Impl {
            fn Activate(&self, _: &PCWSTR, said: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
                // SAFETY: when it is one, Windows' string ends with a zero and is valid during this call.
                let said = if said.is_null() { String::new() } else { unsafe { said.to_string() }.unwrap_or_default() };
                (self.0)(&said);
                Ok(())
            }
        }
    }

    /// Shows a notification, with a button titled `button` if there is one. A click does what
    /// [`super::click_action`] says, wherever the notification is by then.
    pub(super) fn show(app: &AppHandle, title: &str, body: &str, entry: Entry, button: Option<String>) {
        let (app, title, body) = (app.clone(), title.to_string(), body.to_string());
        let asked = TAKEN_BACK.load(Ordering::SeqCst);
        // Another program of Windows draws it: never waited for on the main thread.
        tauri::async_runtime::spawn_blocking(move || {
            let show = || {
                let id = ROUTES.lock().map(|mut routes| routes.push(launch(), entry)).unwrap_or_default();
                if let Err(e) = deliver(&app, &title, &body, &id, button.as_deref()) {
                    tracing::warn!("notification: {e}");
                }
            };
            show_in_time(asked, &TAKEN_BACK, show, || empty_the_list(&app));
        });
    }

    /// Takes every notification of Khairan out of the notification centre.
    pub(super) fn take_back(app: &AppHandle) {
        TAKEN_BACK.fetch_add(1, Ordering::SeqCst);
        let app = app.clone();
        // Another program of Windows holds the list: never waited for on the main thread.
        tauri::async_runtime::spawn_blocking(move || empty_the_list(&app));
    }

    /// How many times the notifications were taken back: what is still to be shown was asked for before the last one, or after.
    static TAKEN_BACK: AtomicU64 = AtomicU64::new(0);

    fn empty_the_list(app: &AppHandle) {
        // Not under PowerShell's name, which is not Khairan's.
        if tauri::is_dev() {
            return;
        }
        let name = HSTRING::from(&app.config().identifier);
        if let Err(e) = ToastNotificationManager::History().and_then(|list| list.ClearWithId(&name)) {
            tracing::warn!("notifications: the system still lists them: {e}");
        }
    }

    fn deliver(app: &AppHandle, title: &str, body: &str, id: &str, button: Option<&str>) -> Result<()> {
        let toast = toast(title, body, id, button)?;
        // The other way that Windows tells of a click, for as long as Khairan runs: the only one when it cannot call it.
        let handle = app.clone();
        toast.Activated(&TypedEventHandler::new(move |_: Ref<'_, ToastNotification>, told: Ref<'_, IInspectable>| {
            clicked(&handle, &told.ok()?.cast::<ToastActivatedEventArgs>()?.Arguments()?.to_string());
            Ok(())
        }))?;
        let name = if tauri::is_dev() { POWERSHELL } else { &app.config().identifier };
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(name))?.Show(&toast)
    }

    /// What Windows draws: the title, the text under it, and the button. Without a sound, as on the
    /// other systems. A click gives `id` back ([`told`]).
    pub(super) fn toast(title: &str, body: &str, id: &str, button: Option<&str>) -> Result<ToastNotification> {
        let xml = XmlDocument::new()?;
        let actions =
            if button.is_some() { format!("<actions><action content='' arguments='{BUTTON}{id}'/></actions>") } else { String::new() };
        xml.LoadXml(&HSTRING::from(format!(
            "<toast launch='{id}'><visual><binding template='ToastGeneric'><text/><text/></binding></visual>{actions}<audio silent='true'/></toast>"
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
    use super::{BUTTON, ClickAction, Entry, Routes, click_action, for_xml, show_in_time, started_for_a_click, told};
    use std::{
        cell::RefCell,
        sync::atomic::{AtomicU64, Ordering},
    };

    /// A notification asked for before everything is deleted does not stay after it, wherever Windows was with it.
    #[test]
    fn a_notification_does_not_outlive_what_it_tells_of() {
        let done = |before: u64, meanwhile: u64| {
            let (taken_back, done) = (AtomicU64::new(7 + before), RefCell::new(vec![]));
            let show = || {
                done.borrow_mut().push("shown");
                taken_back.fetch_add(meanwhile, Ordering::SeqCst);
            };
            show_in_time(7, &taken_back, show, || done.borrow_mut().push("taken back"));
            done.into_inner()
        };
        assert_eq!(done(0, 0), ["shown"]);
        assert_eq!(done(0, 1), ["shown", "taken back"]);
        assert_eq!(done(1, 0), [""; 0]);
    }

    /// A title copied from Word or PowerPoint may hold a vertical tab, their line break, and a message the colours of a terminal.
    #[test]
    fn a_notification_is_not_lost_for_a_character_that_xml_refuses() {
        assert_eq!(for_xml("Revue\u{b}hebdo \u{1b}[31m\0\u{ffff}"), "Revue hebdo  [31m  ");
        let kept = "« Comité <A & B> » : \"c’est bon\"\r\n\tVoir ⏱";
        assert_eq!(for_xml(kept), kept);
    }

    /// What Windows says of a click: which notification, and whether it was on its button.
    #[test]
    fn a_click_of_windows_names_its_notification_and_its_button() {
        assert_eq!(told("steno-7-1"), ("steno-7-1", false));
        assert_eq!(told(&format!("{BUTTON}steno-7-1")), ("steno-7-1", true));
        assert_eq!(told(""), ("", false), "a notification that says nothing");
    }

    /// Windows calls Khairan for a click, by the name that the installer writes in the registry, and says what the notification holds.
    #[cfg(windows)]
    #[test]
    #[expect(unsafe_code, reason = "a click, as Windows tells of it")]
    fn windows_tells_khairan_of_a_click() {
        use ::windows::{
            Win32::{
                System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance},
                UI::Notifications::INotificationActivationCallback,
            },
            core::w,
        };
        let (tell, clicks) = std::sync::mpsc::channel();
        super::win::class::register(move |said| tell.send(said.to_string()).unwrap()).unwrap();
        // SAFETY: `register` made this thread one of COM's; Windows gives an object of the interface that is asked for.
        let khairan: INotificationActivationCallback =
            unsafe { CoCreateInstance(&super::win::class::NAME, None, CLSCTX_LOCAL_SERVER) }.unwrap();
        // SAFETY: both strings are constants, and nothing was written in the notification.
        unsafe { khairan.Activate(w!("app.khairan.app"), w!("steno-7-1"), &[]) }.unwrap();
        assert_eq!(clicks.recv_timeout(std::time::Duration::from_secs(10)).unwrap(), "steno-7-1");

        let installer = include_str!("../windows/installer-hooks.nsh");
        assert!(installer.contains(&format!("{{{:?}}}", super::win::class::NAME)), "the installer names another class");
    }

    /// The keyboard waits for the window that is to come, and goes back where it was when none comes.
    #[cfg(windows)]
    #[test]
    #[expect(unsafe_code, reason = "a window of the test's own")]
    fn the_front_is_held_until_another_window_is_there() {
        use std::{
            ptr::{null, null_mut},
            time::{Duration, Instant},
        };
        use windows_sys::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetForegroundWindow, GetWindowThreadProcessId, SW_SHOW, SetForegroundWindow, ShowWindow,
                WS_POPUP,
            },
            w,
        };
        // SAFETY: it takes nothing.
        let front = || unsafe { GetForegroundWindow() };
        let start = Instant::now();
        let holds = super::win::hold_the_front(Duration::from_secs(30));
        let mut program = 0;
        // SAFETY: `program` is valid for writes during this call. Without a window, nothing is written.
        unsafe { GetWindowThreadProcessId(front(), &mut program) };
        assert_eq!(program, std::process::id());

        // SAFETY: the class is one of Windows', both strings end with a zero, and nothing else is given.
        let window =
            unsafe { CreateWindowExW(0, w!("Static"), w!("Khairan"), WS_POPUP, 0, 0, 90, 90, null_mut(), null_mut(), null_mut(), null()) };
        // SAFETY: this thread made it.
        unsafe { ShowWindow(window, SW_SHOW) };
        // SAFETY: the same.
        assert!(unsafe { SetForegroundWindow(window) } != 0);
        holds.join().unwrap();
        assert!(front() == window && start.elapsed() < Duration::from_secs(10));

        let start = Instant::now();
        super::win::hold_the_front(Duration::from_millis(300)).join().unwrap();
        assert!(front() == window && start.elapsed() >= Duration::from_millis(300));
        // SAFETY: this thread made it.
        unsafe { DestroyWindow(window) };
    }

    /// Windows gets the words as they are, those that XML would take for its own marks too.
    #[cfg(windows)]
    #[test]
    fn a_notification_of_windows_says_its_words() {
        for (title, body) in
            [("⏱ Moment marqué (01:09)", ""), ("Compte rendu prêt", "« Comité <A & B> » : \"c’est bon\"\nVoir les décisions")]
        {
            let texts = super::win::toast(title, body, "steno-7-1", None)
                .unwrap()
                .Content()
                .unwrap()
                .GetElementsByTagName(::windows::core::h!("text"))
                .unwrap();
            assert_eq!([0, 1].map(|i| texts.Item(i).unwrap().InnerText().unwrap().to_string()), [title, body]);
        }
    }

    /// A click says which notification it is on; the notice of a call that has ended has a button too, as on macOS.
    #[cfg(windows)]
    #[test]
    fn a_notification_of_windows_says_which_one_it_is_and_has_the_button_it_is_given() {
        use ::windows::{
            Data::Xml::Dom::XmlElement,
            core::{Interface, h},
        };
        let said = |label| {
            let drawn = super::win::toast("Titre", "Texte", "steno-7-1", label).unwrap().Content().unwrap();
            let buttons = drawn.GetElementsByTagName(h!("action")).unwrap();
            let button = |i| buttons.Item(i).unwrap().cast::<XmlElement>().unwrap();
            let buttons: Vec<_> = (0..buttons.Length().unwrap())
                .map(|i| [h!("content"), h!("arguments")].map(|name| button(i).GetAttribute(name).unwrap().to_string()))
                .collect();
            (drawn.DocumentElement().unwrap().GetAttribute(h!("launch")).unwrap().to_string(), buttons)
        };
        assert_eq!(said(None), ("steno-7-1".into(), vec![]));
        assert_eq!(said(Some("Arrêter l’écoute")), ("steno-7-1".into(), vec![["Arrêter l’écoute".into(), format!("{BUTTON}steno-7-1")]]));
    }

    /// Windows starts Khairan with this word for a click, and nobody else does.
    #[test]
    fn a_khairan_started_for_a_click_knows_it() {
        let started = |args: &[&str]| started_for_a_click(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert!(started(&[r"C:\Users\lea\AppData\Local\Programs\Khairan\khairan-app.exe", "-Embedding"]));
        assert!(!started(&["khairan-app.exe"]) && !started(&["khairan-app.exe", "--autostart"]));
    }

    /// The database knows that a core runs, and not whether it shows a window: `khairan daemon` would keep a click from opening Khairan.
    #[cfg(windows)]
    #[test]
    fn a_khairan_sees_the_one_that_is_open() {
        let name = ::windows::core::HSTRING::from(format!("khairan-test-{}", std::process::id()));
        assert!(!super::win::another_has(&name));
        assert!(super::win::another_has(&name));
    }

    fn opens(route: Option<&str>) -> Option<ClickAction> {
        Some(ClickAction::Open { route: route.map(String::from) })
    }

    /// Each notification gets its own identifier, which a click turns back into its route, once: Windows may tell of one click in
    /// two ways, and the second would take the user from the page that the first opened to the home page.
    #[test]
    fn a_click_finds_the_route_of_its_notification() {
        let mut routes = Routes::new();
        let live = routes.add(7, Some("/live".into()));
        let plain = routes.add(7, None);
        let settings = routes.add(7, Some("/settings?section=audio".into()));
        assert_ne!(live, settings);
        assert_ne!(live, plain);
        assert_eq!(routes.click(Some(&settings), false), opens(Some("/settings?section=audio")));
        assert_eq!(routes.click(Some(&live), false), opens(Some("/live")));
        assert_eq!(routes.click(Some(&plain), false), opens(None));
        assert_eq!(routes.click(Some(&live), false), None, "a click is used once");
        assert_eq!(routes.click(Some("steno-1-1"), false), opens(None), "a notification from another launch");
        assert_eq!(routes.click(None, false), opens(None));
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
        assert_eq!(routes.click(Some(&ids[0]), false), opens(None));
        assert_eq!(routes.click(Some(&ids[1]), false), opens(Some("/r1")));
        assert_eq!(routes.click(Some(&ids[Routes::CAPACITY]), false), opens(Some(&format!("/r{}", Routes::CAPACITY))));
    }

    /// A call-end notice (#1291): its body opens the Live screen, its button stops listening for
    /// its own notice, and a click is used once.
    #[test]
    fn a_call_end_notice_opens_the_live_screen_and_stops_its_own_notice() {
        let mut routes = Routes::new();
        let (first, second) = (routes.add_call_end(7, 42), routes.add_call_end(7, 43));
        assert_eq!(routes.click(Some(&first), true), Some(ClickAction::StopListening { notice: 42 }));
        assert_eq!(routes.click(Some(&first), true), None, "a click is used once");
        assert_eq!(routes.click(Some(&second), false), opens(Some("/live")));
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
