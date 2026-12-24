mod fakes;

use fakes::FakeSpeakers;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSMenu, NSSlider};
use objc2_foundation::NSString;
use std::any::Any;
use thune::{
    app::{App, OnKey},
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
    let listen = |_: OnKey| Some(Box::new(()) as Box<dyn Any>);
    let mut app = App::new(FakeSpeakers::new(), path.clone(), Box::new(listen), || {
        false
    });
    let notes = AppName {
        id: "notes".into(),
        name: "Notes".into(),
    };
    app.front_app_changed(Some(notes.clone()));
    app.mute_front_app();
    let controller = Controller::new(app, main);

    let menu = NSMenu::new(main);
    menu.setAutoenablesItems(false);
    let open = || {
        controller.fill(&menu);
        &*menu
    };
    let mute_rules = || {
        let item = open().itemWithTitle(&NSString::from_str("Mute")).unwrap();
        assert!(item.isEnabled(), "the mute rules can't be reached");
        item.submenu().unwrap()
    };

    choose(open(), "Creamy");
    choose(open(), "Play Sounds");
    slide(open(), "Volume", 0.25);
    slide(open(), "Variation", 0.5);
    choose(&mute_rules(), "While the Microphone Is in Use");
    let expected = Settings {
        on: false,
        profile: Profile::Creamy,
        volume: 0.25,
        variation: 0.5,
        mute_on_calls: false,
        muted_apps: vec![notes],
    };
    assert_eq!(Settings::load(&path), expected);

    choose(&mute_rules(), "In Notes");
    choose(open(), "Play Sounds");
    assert_eq!(
        Settings::load(&path),
        Settings {
            on: true,
            muted_apps: vec![],
            ..expected
        }
    );
    println!("the menu changes and saves every setting ... ok");
}
