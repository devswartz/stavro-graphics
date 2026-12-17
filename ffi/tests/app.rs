//! M11: the application-shell API (catalog, controls, focus and key routing,
//! accessibility tree, live counts, disposal). One test function, because
//! the live counts are process-wide and the harness runs tests in parallel.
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

fn node(e: &ChartEngine, id: u64) -> AccessNode {
    e.access_tree()
        .nodes
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("node {id}"))
}

#[test]
fn application_shell() {
    let base = live_counts();
    assert_eq!(base.engines, 0);
    assert_eq!(base.workers, 0);
    assert_eq!(base.surfaces, 0);

    // Catalog: the core's ids exactly, every group, radio sets derived.
    let cat = command_catalog();
    let ids: Vec<_> = cat.iter().map(|c| c.id.as_str()).collect();
    for id in [
        "navigate.chart",
        "navigate.gallery",
        "navigate.next",
        "navigate.previous",
        "view.zoom-in",
        "view.zoom-125",
        "view.print-preview",
        "pen.highlighter",
        "pen.color-blue",
        "pen.width-thick",
        "pen.smoothing",
        "edit.undo",
        "edit.redo",
        "edit.clear",
    ] {
        assert!(ids.contains(&id), "{id} not in {ids:?}");
    }
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "duplicate ids");
    for g in [
        CommandGroup::Edit,
        CommandGroup::View,
        CommandGroup::Navigate,
        CommandGroup::Pen,
    ] {
        assert!(cat.iter().any(|c| c.group == g), "{g:?}");
    }
    let radio = |id: &str| cat.iter().find(|c| c.id == id).unwrap().radio.clone();
    assert_eq!(radio("navigate.gallery"), "card");
    assert_eq!(radio("pen.eraser"), "tool");
    assert_eq!(radio("pen.color-red"), "color");
    assert_eq!(radio("pen.width-thin"), "width");
    assert_eq!(radio("edit.undo"), "");
    assert!(!alternate_shortcuts().is_empty());

    let a = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.).unwrap();
    let b = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.).unwrap();
    a.render().unwrap();
    assert_eq!(live_counts().engines, base.engines + 2);
    assert_eq!(live_counts().workers, base.workers + 2);
    assert_eq!(live_counts().surfaces, base.surfaces + 1);
    let c = a.controls().unwrap();
    assert_eq!(c.commands.len(), cat.len());
    assert_eq!(c.card, "chart");
    let state =
        |c: &ControlState, id: &str| c.commands.iter().find(|s| s.id == id).cloned().unwrap();
    assert!(!state(&c, "navigate.previous").enabled);
    assert!(state(&c, "navigate.next").enabled);
    assert!(!state(&c, "edit.undo").enabled);

    // Command vs shortcut through the area key routing: identical state
    // and identical frames.
    let mut t = 1.;
    for c in &cat {
        let Some(s) = &c.shortcut else { continue };
        if c.id == "view.print-preview" || c.id == "edit.clear" {
            continue;
        }
        t += 1.;
        let ra = a.command(c.id.clone(), t);
        let rb = b.area_key(s.key.clone(), s.shift, s.alt, s.command, t);
        assert_eq!(ra.handled, rb.handled, "{}", c.id);
        let ta = settle(&a, t);
        settle(&b, t);
        t = ta;
        assert_eq!(a.controls().unwrap(), b.controls().unwrap(), "{}", c.id);
        assert_eq!(a.viewport_summary(), b.viewport_summary(), "{}", c.id);
    }
    assert!(
        a.render().unwrap().rgba == b.render().unwrap().rgba,
        "frames differ"
    );
    // Previous/next walk the cards.
    t += 1.;
    a.command("navigate.chart".into(), t);
    t = settle(&a, t);
    assert!(a.command("navigate.next".into(), t).handled);
    t = settle(&a, t);
    assert_eq!(a.controls().unwrap().card, "gallery");
    assert!(a.command("navigate.previous".into(), t).handled);
    t = settle(&a, t);
    assert_eq!(a.controls().unwrap().card, "chart");
    // Radio checks follow commands.
    a.command("pen.highlighter".into(), t);
    a.command("pen.color-blue".into(), t);
    let c = a.controls().unwrap();
    assert!(state(&c, "pen.highlighter").checked);
    assert!(!state(&c, "pen.pen").checked);
    assert!(state(&c, "pen.color-blue").checked);
    assert_eq!(c.tool, InkTool::Highlighter);

    // Accessibility: a document root, headings, word buttons; Click on a
    // word selects it; bounds follow zoom.
    a.command("view.zoom-actual".into(), t);
    t = settle(&a, t);
    let tree = a.access_tree();
    assert_eq!(tree.nodes[0].role, AccessRole::Document);
    assert!(tree.nodes[0].actions.contains(&AccessAction::Increment));
    assert!(tree
        .nodes
        .iter()
        .any(|n| n.role == AccessRole::Heading && n.level == 1));
    assert!(tree.nodes.iter().any(|n| n.role == AccessRole::Figure));
    let word = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::Button)
        .expect("a word")
        .clone();
    assert!(!word.selected);
    t += 1.;
    assert!(a.access_action(word.id, AccessAction::Click, t).handled);
    assert!(node(&a, word.id).selected);
    t += 1.;
    let z0 = a.controls().unwrap().zoom_percent;
    assert!(a.access_action(1, AccessAction::Increment, t).handled);
    t = settle(&a, t);
    let z1 = a.controls().unwrap().zoom_percent;
    assert!(z1 > z0, "{z0} -> {z1}");
    let zoomed = node(&a, word.id);
    let k = z1 / z0;
    assert!(
        (zoomed.bounds.width - word.bounds.width * k).abs() < 1e-6,
        "{} vs {} x {k}",
        zoomed.bounds.width,
        word.bounds.width
    );
    // Rewrap: a narrower view keeps a valid tree with the words.
    a.resize(500., 700., 2.).unwrap();
    assert!(a
        .access_tree()
        .nodes
        .iter()
        .any(|n| n.role == AccessRole::Button));
    a.resize(900., 700., 2.).unwrap();

    // Text card: focus through the tree, value and selection in UTF-16.
    t += 1.;
    a.command("view.zoom-actual".into(), t);
    a.command("navigate.text".into(), t);
    t = settle(&a, t);
    let input = a
        .access_tree()
        .nodes
        .into_iter()
        .find(|n| n.role == AccessRole::TextInput)
        .expect("text input");
    assert!(input.value.as_deref().is_some_and(|v| !v.is_empty()));
    a.focus(true, t);
    assert!(a.access_action(input.id, AccessAction::Focus, t).handled);
    let c = a.controls().unwrap();
    assert!(c.text_focused && c.has_focus);
    assert!(node(&a, input.id).focused);
    // The text card takes Cmd+Z; plain keys type.
    assert!(a.takes_shortcut("z".into(), false, false, true));
    assert!(!a.takes_shortcut("p".into(), false, false, true));
    assert!(a.area_key("x".into(), false, false, false, t).handled);
    let typed = node(&a, input.id);
    assert_ne!(typed.value, input.value);
    assert!(a.controls().unwrap().can_undo);
    assert!(a.command("edit.undo".into(), t).handled);
    assert_eq!(node(&a, input.id).value, input.value);
    a.focus(false, t + 0.1);
    assert!(!a.controls().unwrap().has_focus);

    // Disposal releases everything, and the worker is joined by then.
    drop(a);
    drop(b);
    assert_eq!(live_counts(), base);

    let report = integration_check().unwrap();
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(v["ops_parity_cases"], 13, "{report}");
    assert_eq!(live_counts(), base);
}

#[test]
fn memory_exports() {
    let a = memory_sample();
    let b = memory_sample();
    let v: serde_json::Value = serde_json::from_str(&a).unwrap();
    assert!(v["process_mb"].as_f64().is_some_and(|m| m > 0.), "{a}");
    let g: serde_json::Value = serde_json::from_str(&memory_growth_check(vec![a, b])).unwrap();
    // Linux: resident memory, judged; two back-to-back samples do not grow 8 MB.
    if cfg!(not(target_os = "macos")) {
        assert_eq!(g["pass"], true, "{g}");
    }
    let one: serde_json::Value =
        serde_json::from_str(&memory_growth_check(vec![memory_sample()])).unwrap();
    assert_eq!(one["pass"], false, "one sample is not a measurement");
}
