//! macOS: položka „GOAT: Zobrazit ve Finderu“ v nabídce Služby (pravý klik).
//!
//! Služba je popsaná v `Info.plist` (klíč `NSServices`) a obsluhuje ji tento
//! objekt. Funguje v libovolné aplikaci (Safari, Slack, Mail…): stačí označit
//! odkaz, nebo v Safari kliknout pravým tlačítkem přímo na odkaz.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSPasteboard, NSPasteboardTypeString, NSPasteboardTypeURL, NSUpdateDynamicServices,
};
use objc2_foundation::NSObjectProtocol;

define_class!(
    // SAFETY: NSObject nemá žádné zvláštní požadavky na podtřídy, Drop neimplementujeme.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoatServiceProvider"]
    struct ServiceProvider;

    unsafe impl NSObjectProtocol for ServiceProvider {}

    impl ServiceProvider {
        /// Volá ji systém: `NSMessage` = `revealLink` v Info.plist.
        #[unsafe(method(revealLink:userData:error:))]
        fn reveal_link(
            &self,
            pboard: &NSPasteboard,
            _user_data: *mut AnyObject,
            _error: *mut *mut AnyObject,
        ) {
            let url_type = unsafe { NSPasteboardTypeURL };
            let text_type = unsafe { NSPasteboardTypeString };
            let text = pboard
                .stringForType(url_type)
                .or_else(|| pboard.stringForType(text_type))
                .map(|s| s.to_string())
                .unwrap_or_default();
            std::thread::spawn(move || crate::bridge::run_cli(&text));
        }
    }
);

impl ServiceProvider {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Zaregistruje obsluhu služby. Volat z hlavního vlákna (setup aplikace).
pub fn register() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let provider = ServiceProvider::new(mtm);
    let any: &AnyObject = &provider;
    unsafe { app.setServicesProvider(Some(any)) };
    // Objekt musí žít po celou dobu běhu aplikace.
    std::mem::forget(provider);
    NSUpdateDynamicServices();
}
