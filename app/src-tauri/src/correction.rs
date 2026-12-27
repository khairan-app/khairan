//! macOS's automatic correction, turned off in Khairan's text fields.
//!
//! When macOS wants to correct the word just typed, it shows its proposal in a bubble, then waits
//! for the next key or click in a loop of its own on the app's main thread
//! (`-[NSCorrectionPanel _interceptEvents]`). Until then nothing else of the app runs there: a
//! global shortcut does nothing, and the text of a meeting stops. Somebody who types a word and
//! goes to another app gives Khairan no key and no click, and leaves it stuck.
//!
//! WebKit has no attribute for this on macOS (`autocorrect` is not read there): only this
//! preference of the app, which is also what its « Correct Spelling Automatically » menu item
//! writes. Fields that check the spelling still underline a misspelled word.

use objc2_foundation::{NSString, NSUserDefaults};

const PREFERENCE: &str = "WebAutomaticSpellingCorrectionEnabled";

/// To call before the first window: WebKit reads the preference once. A choice already made is kept.
pub(crate) fn turn_off() {
    let (defaults, name) = (NSUserDefaults::standardUserDefaults(), NSString::from_str(PREFERENCE));
    if defaults.objectForKey(&name).is_none() {
        defaults.setBool_forKey(false, &name);
    }
}
