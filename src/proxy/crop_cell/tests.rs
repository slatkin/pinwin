use std::sync::{Arc, Mutex};

use super::{cropped, publish, set_listener, uncropped};
use crate::locked;
use crate::proxy::compose::Fraction;

/// The stored value is the composition's crop (DC1): a visible fraction short
/// of the whole surface crops it, and a whole one does not — the unmapped
/// `640 / 640` a steady state reports as much as [`Fraction::whole`].
#[test]
fn the_stored_value_is_the_compositions_crop() {
    let crop = uncropped();
    assert!(!cropped(&crop), "a fresh panel is uncropped");

    publish(&crop, Fraction::of(1, 2).expect("half the surface"));
    assert!(cropped(&crop), "half the surface crops it");

    publish(&crop, Fraction::of(640, 640).expect("the whole surface"));
    assert!(!cropped(&crop), "a whole surface laid over itself is whole");

    publish(&crop, Fraction::of(300, 640).expect("a narrower panel"));
    assert!(cropped(&crop), "a panel narrower than the surface crops");

    publish(&crop, Fraction::whole());
    assert!(!cropped(&crop));
}

/// The listener hears each change once, in order (DC3): a publish the cell
/// already holds calls it not at all, and the changes arrive in the order the
/// panel thread stored them.
#[test]
fn the_listener_hears_each_change_once_in_order() {
    let crop = uncropped();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    set_listener(
        &crop,
        Box::new(move |cropped| {
            locked(&sink).push(cropped);
        }),
    );

    publish(&crop, Fraction::whole());
    publish(&crop, Fraction::of(1, 2).expect("half the surface"));
    publish(&crop, Fraction::of(1, 2).expect("half the surface"));
    publish(&crop, Fraction::whole());
    publish(&crop, Fraction::whole());

    assert_eq!(*locked(&heard), [true, false]);
}
