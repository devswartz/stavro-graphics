//! `stavro-graphics-gtk`: the Stavro Graphics drawing area embedded in a
//! GTK4 application (M11, Linux).
//!
//! ```text
//! stavro-graphics-gtk            open the app
//! stavro-graphics-gtk --smoke [dir]   drive it in the real main loop and
//!                                     write dir/m11-gtk-linux.json
//!   --unjudged                        report the checks without judging
//!                                     them (pass_if_judged, no pass)
//! ```
#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
mod access;
#[cfg(target_os = "linux")]
mod area;
#[cfg(target_os = "linux")]
mod ime;
#[cfg(target_os = "linux")]
mod parity;
#[cfg(target_os = "linux")]
mod smoke;
#[cfg(target_os = "linux")]
mod tiles;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use gtk::prelude::*;
    use gtk::{gio, glib};
    use std::cell::RefCell;
    use std::rc::Rc;

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: stavro-graphics-gtk [--smoke [dir] [--unjudged] [--first-create-only]]");
        return std::process::ExitCode::SUCCESS;
    }
    let smoke_dir = args.iter().position(|a| a == "--smoke").map(|i| {
        args.get(i + 1)
            .filter(|a| !a.starts_with('-'))
            .cloned()
            .unwrap_or_else(|| ".".into())
    });

    let judged = !args.iter().any(|a| a == "--unjudged");
    let first_only = args.iter().any(|a| a == "--first-create-only");

    // A smoke or accessibility run must not hand off to another instance.
    let app = gtk::Application::builder()
        .application_id("com.stavro.GraphicsGtk")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let failed = Rc::new(RefCell::new(None::<String>));
    let new_window = gio::SimpleAction::new("new-window", None);
    {
        let app = app.clone();
        let failed = failed.clone();
        new_window.connect_activate(move |_, _| {
            if let Err(e) = window::build(&app).map(|b| b.window.present()) {
                eprintln!("stavro-graphics-gtk: {e}");
                failed.borrow_mut().get_or_insert(e);
            }
        });
    }
    app.add_action(&new_window);
    let quit = gio::SimpleAction::new("quit", None);
    {
        let app = app.clone();
        quit.connect_activate(move |_, _| app.quit());
    }
    app.add_action(&quit);
    let smoke_result = Rc::new(RefCell::new(None::<bool>));
    {
        let failed = failed.clone();
        let smoke_result = smoke_result.clone();
        app.connect_activate(move |app| {
            window::install_accels(app);
            // The process loads the bundled fonts first; the create is then
            // timed from the request for the window and its area.
            let fonts = std::time::Instant::now();
            let fonts_ms = area::book()
                .ok()
                .map(|_| fonts.elapsed().as_secs_f64() * 1000.);
            match smoke::present_timed(app, fonts_ms) {
                Ok((b, started)) => {
                    if let Some(dir) = smoke_dir.clone() {
                        let app = app.clone();
                        let smoke_result = smoke_result.clone();
                        // Keep the app alive while the script runs.
                        let hold = app.hold();
                        glib::MainContext::default().spawn_local(async move {
                            let ok = smoke::run(&app, b, &dir, started, judged, first_only).await;
                            smoke_result.replace(Some(ok));
                            drop(hold);
                            app.quit();
                        });
                    }
                }
                Err(e) => {
                    eprintln!("stavro-graphics-gtk: {e}");
                    failed.borrow_mut().get_or_insert(e);
                    app.quit();
                }
            }
        });
    }
    let status = app.run_with_args::<&str>(&[]);
    if failed.borrow().is_some() || status != glib::ExitCode::SUCCESS {
        return std::process::ExitCode::FAILURE;
    }
    let smoke = *smoke_result.borrow();
    match smoke {
        Some(false) => std::process::ExitCode::FAILURE,
        _ => std::process::ExitCode::SUCCESS,
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("stavro-graphics-gtk is the Linux (GTK4) host; on this OS use stavro-graphics-demo.");
    std::process::exit(2);
}
