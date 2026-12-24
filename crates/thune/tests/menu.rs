mod fakes;

use fakes::{FakeMac, FakeSpeakers};
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOn, NSMenu, NSMenuDelegate, NSRunningApplication, NSSlider,
    NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSDictionary, NSString};
use thune::{
    app::App,
    menu::Controller,
    settings::{AppName, Settings},
};
use thune_synth::Profile;

/// Chooses an item the way AppKit does, which ignores items that are disabled.
fn choose(menu: &NSMenu, title: &str) {
    let index = menu.indexOfItemWithTitle(&NSString::from_str(title));
    assert!(index >= 0, "no item called {title}");
    let item = menu.itemAtIndex(index).unwrap();
    assert!(item.isEnabled(), "{title} is disabled");
    menu.performActionForItemAtIndex(index);
}

fn slide(menu: &NSMenu, title: &str, value: f64) {
    let item = menu.itemWithTitle(&NSString::from_str(title)).expect(title);
    let row = item.view().unwrap();
    let slider: Retained<NSSlider> = row
        .subviews()
        .iter()
        .find_map(|view| view.downcast().ok())
        .unwrap();
    slider.setDoubleValue(value);
    // SAFETY: sends the slider's own action to its own target.
    unsafe { slider.sendAction_to(slider.action(), slider.target().as_deref()) };
}

fn main() {
    let main = MainThreadMarker::new().unwrap();
    NSApplication::sharedApplication(main);
    let path =
        std::env::temp_dir().join(format!("thune-menu-{}/settings.json", std::process::id()));
    let mac = FakeMac::new();
    let controller = Controller::new(
        App::new(FakeSpeakers::new(), path.clone(), mac.clone()),
        main,
    );

    let menu = controller.menu().expect("the icon has a menu");
    let open = || {
        menu.delegate()
            .expect("the menu asks for its items")
            .menuNeedsUpdate(&menu);
        &*menu
    };
    let has =
        |menu: &NSMenu, title: &str| menu.indexOfItemWithTitle(&NSString::from_str(title)) >= 0;
    let mute_rules = || {
        let item = open().itemWithTitle(&NSString::from_str("Mute")).unwrap();
        assert!(item.isEnabled(), "the mute rules can't be reached");
        item.submenu().unwrap()
    };

    let finder = NSRunningApplication::runningApplicationsWithBundleIdentifier(
        &NSString::from_str("com.apple.finder"),
    );
    let finder = finder.firstObject().expect("Finder is running");
    // SAFETY: the same key, value and centre that AppKit uses, within this process only.
    unsafe {
        let info = NSDictionary::<NSString, AnyObject>::from_slices(
            &[NSWorkspaceApplicationKey],
            &[&**finder],
        );
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .postNotificationName_object_userInfo(
                NSWorkspaceDidActivateApplicationNotification,
                None,
                Some(info.cast_unchecked()),
            );
    }
    let name = finder.localizedName().unwrap().to_string();
    let in_finder = format!("In {name}");
    choose(&mute_rules(), &in_finder);
    assert!(has(open(), &format!("Muted in {name}")));

    choose(open(), "Creamy");
    choose(open(), "Play Sounds");
    slide(open(), "Volume", 0.25);
    slide(open(), "Variation", 0.5);
    let has_tick = |title: &str| {
        let item = open().itemWithTitle(&NSString::from_str(title)).unwrap();
        item.state() == NSControlStateValueOn
    };
    assert!(has_tick("Room Reverb"));
    choose(open(), "Room Reverb");
    assert!(!has_tick("Room Reverb"));
    choose(&mute_rules(), "While the Microphone Is in Use");
    let expected = Settings {
        on: false,
        profile: Profile::Creamy,
        volume: 0.25,
        variation: 0.5,
        reverb: false,
        mute_on_calls: false,
        muted_apps: vec![AppName {
            id: "com.apple.finder".into(),
            name,
        }],
    };
    assert_eq!(Settings::load(&path), expected);

    choose(&mute_rules(), &in_finder);
    choose(open(), "Play Sounds");
    assert_eq!(
        Settings::load(&path),
        Settings {
            on: true,
            muted_apps: vec![],
            ..expected
        }
    );

    assert!(!has(open(), "Allow Input Monitoring…"));
    mac.goings().allowed = false;
    assert!(has(open(), "Input Monitoring is off") && has(open(), "Allow Input Monitoring…"));

    println!("test the menu changes and saves every setting ... ok");
}
