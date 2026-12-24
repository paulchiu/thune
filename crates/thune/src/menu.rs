//! The menu bar item. Shows what [`App`] says and passes choices back to it.

use std::{any::Any, cell::RefCell, path::PathBuf};

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSApplicationActivationPolicy, NSControlStateValueOff,
    NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSRunningApplication,
    NSSlider, NSStatusBar, NSStatusItem, NSTextField, NSVariableStatusItemLength, NSView,
    NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use thune_synth::Profile;

use crate::{
    app::App,
    listener::{self, Listener},
    notice::{Situation, notice},
    settings::AppName,
    speakers::DefaultOutput,
    system,
};

const INPUT_MONITORING: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

/// Runs the menu bar app until someone quits it.
pub fn run(settings: PathBuf) {
    let main = MainThreadMarker::new().expect("the menu runs on the main thread");
    let application = NSApplication::sharedApplication(main);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let listen = |on_key| {
        let listener = Listener::start(on_key).ok()?;
        Some(Box::new(listener) as Box<dyn Any>)
    };
    let app = App::new(
        DefaultOutput,
        settings,
        Box::new(listen),
        system::is_microphone_in_use,
    );
    let _controller = Controller::new(app, main);
    application.run();
}

pub struct State {
    app: RefCell<App>,
    status_item: Retained<NSStatusItem>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Controller` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    pub struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.ivars().app.borrow_mut().listen_if_allowed();
            self.show_state();
            self.fill(menu);
        }
    }

    impl Controller {
        #[unsafe(method(toggle:))]
        fn toggle(&self, _: &NSMenuItem) {
            self.change(|app| app.change(|settings| settings.on = !settings.on));
        }

        #[unsafe(method(pickProfile:))]
        fn pick_profile(&self, item: &NSMenuItem) {
            if let Some(&profile) = Profile::ALL.get(item.tag() as usize) {
                self.change(|app| app.change(|settings| settings.profile = profile));
            }
        }

        #[unsafe(method(setVolume:))]
        fn set_volume(&self, slider: &NSSlider) {
            self.change(|app| app.change(|settings| settings.volume = slider.doubleValue()));
        }

        #[unsafe(method(setVariation:))]
        fn set_variation(&self, slider: &NSSlider) {
            self.change(|app| app.change(|settings| settings.variation = slider.doubleValue()));
        }

        #[unsafe(method(toggleCalls:))]
        fn toggle_calls(&self, _: &NSMenuItem) {
            self.change(|app| {
                app.change(|settings| settings.mute_on_calls = !settings.mute_on_calls);
            });
        }

        #[unsafe(method(muteFrontApp:))]
        fn mute_front_app(&self, _: &NSMenuItem) {
            self.change(App::mute_front_app);
        }

        #[unsafe(method(unmuteApp:))]
        fn unmute_app(&self, item: &NSMenuItem) {
            self.change(|app| app.unmute(item.tag() as usize));
        }

        #[unsafe(method(allow:))]
        fn allow(&self, _: &NSMenuItem) {
            // macOS prompts only the first time, so open the list in System Settings as well.
            listener::ask();
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(INPUT_MONITORING)) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(appActivated:))]
        fn app_activated(&self, notification: &NSNotification) {
            // SAFETY: a constant string that AppKit sets before any code runs.
            let key = unsafe { NSWorkspaceApplicationKey };
            let front = notification
                .userInfo()
                .and_then(|info| info.objectForKey(key))
                .and_then(|app| app.downcast::<NSRunningApplication>().ok());
            self.change(|app| {
                app.front_app_changed(front.as_deref().and_then(name_of));
                app.listen_if_allowed();
            });
        }
    }
);

impl Controller {
    /// Puts an icon in the menu bar for as long as this lives.
    pub fn new(app: App, main: MainThreadMarker) -> Retained<Self> {
        let status_item =
            NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let state = State {
            app: RefCell::new(app),
            status_item,
        };
        let this = Self::alloc(main).set_ivars(state);
        // SAFETY: NSObject's `init` takes nothing and returns the object.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };

        if let Some(button) = this.ivars().status_item.button(main) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("keyboard"),
                Some(&NSString::from_str("Thune")),
            );
            button.setImage(image.as_deref());
        }
        let menu = NSMenu::new(main);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        this.ivars().status_item.setMenu(Some(&menu));

        let workspace = NSWorkspace::sharedWorkspace();
        // SAFETY: the method takes a notification, and `run` keeps the controller until the end.
        unsafe {
            workspace
                .notificationCenter()
                .addObserver_selector_name_object(
                    &this,
                    sel!(appActivated:),
                    Some(NSWorkspaceDidActivateApplicationNotification),
                    None,
                );
        }
        let front = workspace.frontmostApplication();
        this.change(|app| app.front_app_changed(front.as_deref().and_then(name_of)));
        this
    }

    fn change(&self, change: impl FnOnce(&mut App)) {
        change(&mut self.ivars().app.borrow_mut());
        self.show_state();
    }

    /// Dims the icon when no key can be heard.
    fn show_state(&self) {
        if let Some(button) = self.ivars().status_item.button(self.mtm()) {
            button.setAppearsDisabled(!self.ivars().app.borrow().is_listening());
        }
    }

    /// Replaces the menu's items with ones that match how things are now.
    pub fn fill(&self, menu: &NSMenu) {
        let app = self.ivars().app.borrow();
        let settings = app.settings();
        let separate = || menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        menu.removeAllItems();

        let situation = Situation {
            on: settings.on,
            listening: app.is_listening(),
            secure_input: system::is_secure_input_on(),
            on_call: settings.mute_on_calls && system::is_microphone_in_use(),
            muted_app: app.muted_app_in_front().map(|app| app.name.clone()),
        };
        if let Some(notice) = notice(&situation) {
            self.add(menu, &notice, None);
            if !situation.listening {
                self.add(menu, "Allow Input Monitoring…", Some(sel!(allow:)));
            }
            separate();
        }

        check(
            &self.add(menu, "Play Sounds", Some(sel!(toggle:))),
            settings.on,
        );
        separate();
        for (index, profile) in Profile::ALL.into_iter().enumerate() {
            let item = self.add(menu, &title_case(profile.name()), Some(sel!(pickProfile:)));
            item.setTag(index as isize);
            check(&item, profile == settings.profile);
        }
        separate();
        self.add_slider(menu, "Volume", settings.volume, sel!(setVolume:));
        self.add_slider(menu, "Variation", settings.variation, sel!(setVariation:));
        separate();
        let mute = self.add(menu, "Mute", None);
        mute.setEnabled(true);
        mute.setSubmenu(Some(&self.mute_menu(&app)));
        separate();
        self.add_quit(menu);
    }

    fn mute_menu(&self, app: &App) -> Retained<NSMenu> {
        let menu = NSMenu::new(self.mtm());
        menu.setAutoenablesItems(false);
        let calls = self.add(
            &menu,
            "While the Microphone Is in Use",
            Some(sel!(toggleCalls:)),
        );
        check(&calls, app.settings().mute_on_calls);

        if let (Some(front), None) = (app.front_app(), app.muted_app_in_front()) {
            self.add(
                &menu,
                &format!("In {}", front.name),
                Some(sel!(muteFrontApp:)),
            );
        }
        for (index, muted) in app.settings().muted_apps.iter().enumerate() {
            let item = self.add(&menu, &format!("In {}", muted.name), Some(sel!(unmuteApp:)));
            item.setTag(index as isize);
            check(&item, true);
        }
        menu
    }

    /// Adds a line that calls this controller, or one that can't be chosen.
    fn add(&self, menu: &NSMenu, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        let item = NSMenuItem::new(self.mtm());
        item.setTitle(&NSString::from_str(title));
        item.setEnabled(action.is_some());
        // SAFETY: every action passed in is a method of this class that takes the item.
        unsafe {
            item.setAction(action);
            item.setTarget(Some(self));
        }
        menu.addItem(&item);
        item
    }

    fn add_quit(&self, menu: &NSMenu) {
        let item = self.add(menu, "Quit Thune", Some(sel!(terminate:)));
        item.setKeyEquivalent(&NSString::from_str("q"));
        let application: &AnyObject = &NSApplication::sharedApplication(self.mtm());
        // SAFETY: NSApplication has a `terminate:` method.
        unsafe { item.setTarget(Some(application)) };
    }

    /// Adds a labelled slider that reports once, when it is let go.
    fn add_slider(&self, menu: &NSMenu, title: &str, value: f64, action: Sel) {
        let main = self.mtm();
        let title = NSString::from_str(title);
        let frame =
            |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));

        let label = NSTextField::labelWithString(&title, main);
        label.setFrame(frame(24.0, 5.0, 66.0, 18.0));
        // SAFETY: every action passed in is a method of this class that takes the slider.
        let slider = unsafe {
            NSSlider::sliderWithValue_minValue_maxValue_target_action(
                value,
                0.0,
                1.0,
                Some(self),
                Some(action),
                main,
            )
        };
        slider.setFrame(frame(92.0, 4.0, 134.0, 20.0));
        slider.setContinuous(false);
        slider.setAccessibilityLabel(Some(&title));

        let row = NSView::initWithFrame(NSView::alloc(main), frame(0.0, 0.0, 240.0, 28.0));
        row.addSubview(&label);
        row.addSubview(&slider);
        let item = NSMenuItem::new(main);
        item.setTitle(&title);
        item.setView(Some(&row));
        menu.addItem(&item);
    }
}

fn check(item: &NSMenuItem, on: bool) {
    item.setState(if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
}

fn name_of(app: &NSRunningApplication) -> Option<AppName> {
    let id = app.bundleIdentifier()?.to_string();
    let name = app
        .localizedName()
        .map_or_else(|| id.clone(), |name| name.to_string());
    Some(AppName { id, name })
}

/// "thocky deep" becomes "Thocky Deep".
fn title_case(name: &str) -> String {
    let capitalised = name.split(' ').map(|word| {
        let (first, rest) = word.split_at(word.len().min(1));
        first.to_uppercase() + rest
    });
    capitalised.collect::<Vec<_>>().join(" ")
}
