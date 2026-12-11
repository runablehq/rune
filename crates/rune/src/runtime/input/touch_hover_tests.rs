use super::*;
use crate::{Color, ScrollSpec, col, el};

#[derive(Default)]
struct S { hovers: Vec<(usize, bool)> }

fn view(_: &S, _: &mut Cx<S>) -> El {
    col().size(200.0, 300.0)
        .child(col().key("list").w_full().h(300.0).scroll(ScrollSpec { stick_bottom: false })
            .children((0..60).map(|i| el().key(format!("row{i}")).w_full().h(40.0)
                .hover(Color::p3(0.9, 0.9, 0.9))
                .on_press(|_: &mut S| {})
                .on_hover_change(move |s: &mut S, inside, _| s.hovers.push((i, inside))))))
}

fn rig() -> Runtime<S> {
    let mut rt = Runtime::new(S::default(), view, (200.0, 300.0), Env::default());
    rt.check_live_only(false);
    rt.frame(0.0);
    rt
}

fn offset(rt: &Runtime<S>) -> f64 {
    let id = rt.tree.nodes.iter().find(|n| n.key.as_deref() == Some("list")).unwrap().id;
    rt.scroll.scrolls[&id].offset
}

#[test]
fn a_touch_pan_and_its_momentum_hover_nothing_and_rebuild_nothing() {
    let mut rt = rig();
    let (hovers, rebuilds) = (rt.state.hovers.len(), rt.stats.rebuilds);
    let mut t = 0.0;
    rt.touch(1, TouchPhase::Started, 100.0, 250.0, t);
    for i in 1..=12 {
        t = i as f64 * 0.012;
        rt.touch(1, TouchPhase::Moved, 100.0, 250.0 - 18.0 * i as f32, t);
        rt.frame(t);
    }
    rt.touch(1, TouchPhase::Ended, 100.0, 250.0 - 18.0 * 12.0, t + 0.004);
    let lifted = offset(&rt);
    for i in 1..=90 { rt.frame(t + i as f64 / 60.0); }
    assert!(offset(&rt) > lifted + 100.0, "the list coasted on: {} after {lifted}", offset(&rt));
    assert_eq!(&rt.state.hovers[hovers..], &[], "rows slid under the finger without hovering");
    assert_eq!(rt.stats.rebuilds - rebuilds, 0, "no rebuilds");
}

#[test]
fn a_wheel_under_a_resting_mouse_still_moves_hover_to_the_row_beneath() {
    let mut rt = rig();
    rt.pointer_move(100.0, 20.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.hovers, [(0, true)]);
    rt.wheel(100.0, 20.0, -80.0);
    for i in 2..=40 { rt.frame(i as f64 / 60.0); }
    assert!(offset(&rt) >= 80.0, "the wheel scrolled: {}", offset(&rt));
    assert_eq!(rt.state.hovers.first(), Some(&(0, true)));
    assert_eq!(rt.state.hovers.last(), Some(&(2, true)), "hover follows the rows under the mouse: {:?}", rt.state.hovers);
    assert!(rt.state.hovers.contains(&(0, false)));
}
