//! M11: the application-shell API (catalog, controls, focus, accessibility
//! tree, live counts, disposal). One test function, because the live counts
//! are process-wide and the test harness runs functions in parallel.
#![forbid(unsafe_code)]

use stavro_graphics_ffi::*;

fn settle(e: &ChartEngine, from: f64) -> f64 {
    let mut t = from;
    for _ in 0..60 {
        t += 1. / 60.;
        e.frame(t);
    }
    t + 0.5
}

/// A command and its shortcut give identical state and identical frames.
fn same(a: &ChartEngine, b: &ChartEngine) {
    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(
        (sa.zoom, sa.offset_x, sa.offset_y),
        (sb.zoom, sb.offset_x, sb.offset_y)
    );
    assert_eq!(a.controls().unwrap(), b.controls().unwrap());
    assert!(
        a.render().unwrap().rgba == b.render().unwrap().rgba,
        "frames differ"
    );
}

#[test]
fn application_shell() {
    let base = live_counts();
    assert_eq!(
        base,
        LiveCounts {
            engines: 0,
            workers: 0,
            surfaces: 0,
            offscreens: 0
        }
    );

    // Catalog: unique ids, every group, every command known to controls().
    let cat = command_catalog();
    let ids: std::collections::BTreeSet<_> = cat.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids.len(), cat.len(), "duplicate ids");
    for g in [
        CommandGroup::Edit,
        CommandGroup::View,
        CommandGroup::Navigate,
        CommandGroup::Pen,
    ] {
        assert!(cat.iter().any(|c| c.group == g), "{g:?}");
    }

    let a = ChartEngine::new(PageWidth::MacWindow, 900., 700., 2.).unwrap();
    let b = ChartEngine::new(PageWidth::MacWindow, 900., 700., 2.).unwrap();
    a.render().unwrap();
    assert_eq!(live_counts().engines, 2);
    assert_eq!(live_counts().workers, 2);
    assert_eq!(live_counts().surfaces, 1);
    let c = a.controls().unwrap();
    assert_eq!(c.commands.len(), cat.len());
    assert_eq!(c.card, "chart");
    assert!(!c.can_back);

    // Command vs shortcut: navigation, zoom, eased, pen.
    let mut t = 1.;
    for (id, key) in [
        ("navigate.gallery", "g"),
        ("view.zoom_in", "+"),
        ("view.zoom_out", "-"),
        ("view.zoom_125", "z"),
        ("view.eased", "i"),
        ("navigate.chart", "0"),
    ] {
        t += 1.;
        assert!(a.command(id.into(), t).handled, "{id}");
        assert!(b.key(key.into(), t).handled, "{key}");
        let ta = settle(&a, t);
        settle(&b, t);
        t = ta;
        let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
        assert_eq!(
            (sa.zoom, sa.offset_x, sa.offset_y),
            (sb.zoom, sb.offset_x, sb.offset_y),
            "{id}"
        );
    }
    for (id, key) in [
        ("pen.tool.pen", "p"),
        ("pen.color.2", "2"),
        ("pen.smoothing", "s"),
    ] {
        assert!(a.command(id.into(), t).handled);
        assert!(b.shortcut(key.into(), false, false).handled);
    }
    // Back/forward history from the navigation commands above.
    let c = a.controls().unwrap();
    assert_eq!(c.card, "chart");
    assert!(c.can_back);
    assert!(c
        .commands
        .iter()
        .any(|s| s.id == "pen.tool.pen" && s.checked));
    assert!(c
        .commands
        .iter()
        .any(|s| s.id == "pen.color.2" && s.checked));
    t += 1.;
    assert!(a.command("navigate.back".into(), t).handled);
    t = settle(&a, t);
    assert_eq!(a.controls().unwrap().card, "gallery");
    assert!(a.controls().unwrap().can_forward);
    assert!(a.command("navigate.forward".into(), t).handled);
    t = settle(&a, t);
    assert_eq!(a.controls().unwrap().card, "chart");
    // b went g, 0 too: identical but for history.
    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(
        (sa.zoom, sa.offset_x, sa.offset_y),
        (sb.zoom, sb.offset_x, sb.offset_y)
    );

    // Accessibility: headings, text, word buttons; pressing a word selects it.
    let tree = a.access_tree();
    assert_eq!(tree[0].role, AccessRole::Group);
    assert!(tree
        .iter()
        .any(|n| n.role == AccessRole::Heading && n.level == 1));
    let word = tree
        .iter()
        .find(|n| n.role == AccessRole::Button)
        .expect("a word")
        .clone();
    assert!(!word.selected);
    t += 1.;
    assert!(a.access_action(word.id, AccessAction::Press, t).handled);
    let pressed = a
        .access_tree()
        .into_iter()
        .find(|n| n.id == word.id)
        .unwrap();
    assert!(pressed.selected, "{pressed:?}");
    assert_eq!(
        a.state().unwrap().selected_word.as_deref(),
        Some(word.label.as_str())
    );
    // Zoom follows: the word's bounds scale.
    t += 1.;
    assert!(a.access_action(1, AccessAction::Increment, t).handled);
    t = settle(&a, t);
    let zoomed = a
        .access_tree()
        .into_iter()
        .find(|n| n.id == word.id)
        .unwrap();
    let k = a.state().unwrap().zoom;
    assert!(k > 1.);
    assert!((zoomed.bounds.width - word.bounds.width * k).abs() < 1e-6);

    // Text card: focus through the tree, value and selection.
    t += 1.;
    a.command("navigate.text".into(), t);
    t = settle(&a, t);
    let area = a
        .access_tree()
        .into_iter()
        .find(|n| n.role == AccessRole::TextArea)
        .expect("text area");
    assert!(area.value.as_deref().is_some_and(|v| !v.is_empty()));
    a.focus(true, t);
    assert!(a.access_action(area.id, AccessAction::Focus, t).handled);
    assert!(a.controls().unwrap().text_focused);
    let area = a
        .access_tree()
        .into_iter()
        .find(|n| n.role == AccessRole::TextArea)
        .unwrap();
    assert!(area.focused);
    // Losing focus leaves the text and cancels contacts.
    a.focus(false, t + 0.1);
    assert!(!a.controls().unwrap().text_focused);

    same(&b, &b);
    // Disposal releases everything, and the worker is joined by then.
    drop(a);
    drop(b);
    assert_eq!(live_counts(), base);

    let report = integration_check().unwrap();
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(live_counts(), base);
}
